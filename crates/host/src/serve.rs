//! The IPC serve loop: accepts clients, runs their requests on the service, streams events
//! and `play` frames. Moved from the daemon so the app's host serves the same way.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use lemusync_api::{Event, PlayAnswer, Request, Response};
use lemusync_engine::{PlayCall, PlayFrame, ServiceHandle};
use lemusync_ipc::{Incoming, Server};
use tokio::sync::{broadcast, mpsc};

/// What a hook returns.
pub type HookFuture<'a> = Pin<Box<dyn Future<Output = ()> + Send + 'a>>;

/// How long a hook may run before the request goes on without it.
pub const HOOK_TIMEOUT: Duration = Duration::from_secs(120);

/// Runs around requests that read or write saves (`touches_saves`). Never fails a request: log instead.
///
/// Hooks are per connection and may overlap across connections, so an implementation that needs
/// exclusion must lock itself (the Android one does). Syncs the service starts by itself never
/// call hooks (Android runs the service with `background: false`, D62). Each hook is bounded by
/// [`HOOK_TIMEOUT`]; on expiry it is dropped, logged, and the request carries on.
pub trait Hooks: Send + Sync {
    /// Before the service runs `req`.
    fn before<'a>(&'a self, req: &'a Request) -> HookFuture<'a>;
    /// After the service answered `req`.
    fn after<'a>(&'a self, req: &'a Request) -> HookFuture<'a>;
}

/// No hooks: the daemon's.
pub struct NoHooks;

impl Hooks for NoHooks {
    fn before<'a>(&'a self, _: &'a Request) -> HookFuture<'a> {
        Box::pin(async {})
    }
    fn after<'a>(&'a self, _: &'a Request) -> HookFuture<'a> {
        Box::pin(async {})
    }
}

/// Whether `req` reads or writes saves. No `_` arm: a new request forces a choice here.
#[must_use]
pub fn touches_saves(req: &Request) -> bool {
    match req {
        Request::Sync { .. }
        | Request::Restore { .. }
        | Request::Resolve { .. }
        | Request::Scan
        | Request::AccountsMap { .. }
        | Request::AccountsRecover { .. }
        | Request::AccountsCreate { .. }
        | Request::ConfirmFirstSync
        | Request::Join { .. }
        | Request::GrantAdd { .. } => true,
        Request::Status
        | Request::Pause { .. }
        | Request::Resume
        | Request::Conflicts
        | Request::Games
        | Request::History { .. }
        | Request::LeaseStatus
        | Request::Doctor
        | Request::Subscribe
        | Request::Shutdown
        | Request::Init { .. }
        | Request::BackendAddFs { .. }
        | Request::BackendAddS3 { .. }
        | Request::GrantList
        | Request::PlayersAdd { .. }
        | Request::PlayersList
        | Request::ResolveGame { .. }
        | Request::GameNames
        | Request::LeaseRelease { .. }
        | Request::AliasAdd { .. }
        | Request::AliasRemove { .. }
        | Request::AliasRename { .. }
        | Request::Aliases
        | Request::NameSet { .. }
        | Request::NameRemove { .. }
        | Request::Config(_)
        | Request::Play { .. }
        | Request::Answer(_) => false,
    }
}

/// Serves IPC clients until the task is aborted. `quit` hears a `Shutdown` request.
pub async fn serve(
    server: Server,
    handle: ServiceHandle,
    hooks: Arc<dyn Hooks>,
    quit: mpsc::Sender<()>,
) {
    serve_with_timeout(server, handle, hooks, quit, HOOK_TIMEOUT).await;
}

async fn serve_with_timeout(
    server: Server,
    handle: ServiceHandle,
    hooks: Arc<dyn Hooks>,
    quit: mpsc::Sender<()>,
    hook_timeout: Duration,
) {
    loop {
        match server.accept().await {
            Ok(incoming) => {
                tokio::spawn(connection(
                    incoming,
                    handle.clone(),
                    hooks.clone(),
                    quit.clone(),
                    hook_timeout,
                ));
            }
            Err(e) => {
                tracing::warn!("ipc accept failed: {e}");
                // A broken listener must not spin.
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
        }
    }
}

async fn connection(
    incoming: Incoming,
    handle: ServiceHandle,
    hooks: Arc<dyn Hooks>,
    quit: mpsc::Sender<()>,
    hook_timeout: Duration,
) {
    let mut conn = match incoming.handshake().await {
        Ok(Some(c)) => c,
        Ok(None) => return,
        Err(e) => {
            tracing::info!("ipc handshake failed: {e}");
            return;
        }
    };
    tracing::info!("ipc client {} connected", conn.client());
    while let Some(request) = conn.recv().await {
        match request {
            Request::Subscribe => {
                let mut rx = handle.subscribe();
                if conn.send(&Response::Subscribed).await.is_err()
                    || conn
                        .event(&Event::StatusChanged(handle.status()))
                        .await
                        .is_err()
                {
                    return;
                }
                loop {
                    match rx.recv().await {
                        Ok(e) => {
                            if conn.event(&e).await.is_err() {
                                return;
                            }
                        }
                        Err(broadcast::error::RecvError::Lagged(n)) => {
                            tracing::info!("ipc subscriber lagged by {n} events");
                        }
                        Err(broadcast::error::RecvError::Closed) => return,
                    }
                }
            }
            Request::Play {
                player,
                emulator,
                game,
                args,
            } => {
                let call = PlayCall {
                    player,
                    emulator,
                    game,
                    args,
                    io: None,
                };
                if !play(&mut conn, &handle, call).await {
                    return;
                }
            }
            Request::Shutdown => {
                let r = handle.call(Request::Shutdown).await;
                let _ = conn.send(&r).await;
                let _ = quit.send(()).await;
                return;
            }
            other => {
                // Clone only when hooked: unhooked requests may carry secrets (Join, Init).
                let r = if touches_saves(&other) {
                    bounded("before", hooks.before(&other), hook_timeout).await;
                    let r = handle.call(other.clone()).await;
                    bounded("after", hooks.after(&other), hook_timeout).await;
                    r
                } else {
                    handle.call(other).await
                };
                if conn.send(&r).await.is_err() {
                    return;
                }
            }
        }
    }
}

async fn bounded(which: &str, hook: HookFuture<'_>, limit: Duration) {
    if tokio::time::timeout(limit, hook).await.is_err() {
        tracing::warn!("{which} hook timed out after {limit:?}; going on without it");
    }
}

/// `play` for a client: steps and questions go out as frames, answers come back. Once the
/// client is gone the session still runs to the end (upload, lease release), every later
/// question gets the non-interactive answer. `false` when the client is gone.
async fn play(
    conn: &mut lemusync_ipc::Connection,
    handle: &ServiceHandle,
    mut call: PlayCall,
) -> bool {
    let (tx, mut rx) = mpsc::unbounded_channel();
    call.io = Some(tx);
    let h = handle.clone();
    let done = h.play(call);
    tokio::pin!(done);
    let mut alive = true;
    loop {
        tokio::select! {
            r = &mut done => {
                return alive && conn.send(&r).await.is_ok();
            }
            Some(frame) = rx.recv() => match frame {
                PlayFrame::Event(e) => {
                    alive = alive && conn.send(&Response::PlayEvent(e)).await.is_ok();
                }
                PlayFrame::Ask(q, reply) => {
                    let answer = if alive && conn.send(&Response::Prompt(q)).await.is_ok() {
                        match conn.recv().await {
                            Some(Request::Answer(a)) => a,
                            Some(_) => PlayAnswer::Refuse,
                            None => {
                                alive = false;
                                PlayAnswer::Refuse
                            }
                        }
                    } else {
                        alive = false;
                        PlayAnswer::Refuse
                    };
                    let _ = reply.send(answer);
                }
            },
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    #![allow(clippy::unwrap_used, clippy::panic)] // tests: a failure here is a failed test

    use std::sync::Mutex;

    use lemusync_engine::{Engine, EngineEnv, FakeProbe, Locations, MemorySecrets, Service};
    use lemusync_ipc::Client;

    use super::*;

    /// Records `before:<name>` / `after:<name>` in order.
    #[derive(Default)]
    struct Counting(Mutex<Vec<String>>);

    fn name(req: &Request) -> &'static str {
        match req {
            Request::Sync { .. } => "sync",
            Request::Status => "status",
            Request::Games => "games",
            Request::Subscribe => "subscribe",
            Request::Shutdown => "shutdown",
            other => panic!("test helper: unexpected request {other:?}"),
        }
    }

    impl Hooks for Counting {
        fn before<'a>(&'a self, req: &'a Request) -> HookFuture<'a> {
            self.0.lock().unwrap().push(format!("before:{}", name(req)));
            Box::pin(async {})
        }
        fn after<'a>(&'a self, req: &'a Request) -> HookFuture<'a> {
            self.0.lock().unwrap().push(format!("after:{}", name(req)));
            Box::pin(async {})
        }
    }

    fn st(s: &str) -> String {
        s.to_owned()
    }

    #[test]
    fn touches_saves_pins_every_true_variant() {
        use lemusync_api::{JoinWire, MapChoiceWire};
        let secret = lemusync_api::Secret::new(zeroize::Zeroizing::new(st("s")));
        for r in [
            Request::Sync { dry_run: false },
            Request::Restore {
                player: st("p"),
                emulator: st("e"),
                game: st("g"),
                what: st("w"),
            },
            Request::Resolve {
                player: st("p"),
                emulator: st("e"),
                game: st("g"),
                keep: st("k"),
            },
            Request::Scan,
            Request::AccountsMap {
                player: st("p"),
                emulator: st("e"),
                account: st("a"),
                choice: MapChoiceWire::Ask,
            },
            Request::AccountsRecover {
                emulator: st("e"),
                account: st("a"),
                player: st("p"),
            },
            Request::AccountsCreate {
                player: st("p"),
                emulator: st("e"),
                name: None,
            },
            Request::ConfirmFirstSync,
            Request::Join {
                secret: JoinWire::Recovery(secret),
            },
            Request::GrantAdd { path: st("/x") },
        ] {
            assert!(touches_saves(&r), "{r:?}");
        }
    }

    #[test]
    fn touches_saves_is_false_for_the_rest() {
        for r in [
            Request::Status,
            Request::Games,
            Request::Subscribe,
            Request::Shutdown,
            Request::Resume,
            Request::Conflicts,
            Request::GrantList,
        ] {
            assert!(!touches_saves(&r), "{r:?}");
        }
    }

    /// Sleeps far past any timeout in `before`.
    struct Slow(Mutex<Vec<&'static str>>);

    impl Hooks for Slow {
        fn before<'a>(&'a self, _: &'a Request) -> HookFuture<'a> {
            self.0.lock().unwrap().push("before");
            Box::pin(tokio::time::sleep(Duration::from_secs(3600)))
        }
        fn after<'a>(&'a self, _: &'a Request) -> HookFuture<'a> {
            self.0.lock().unwrap().push("after");
            Box::pin(async {})
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_hook_past_the_timeout_still_gets_the_request_answered() {
        let root = tempfile::tempdir().unwrap();
        let mut env = EngineEnv::system().unwrap();
        env.locations = Locations::under(root.path());
        env.secrets = Arc::new(MemorySecrets::default());
        env.processes = Arc::new(FakeProbe::default());
        let engine = Engine::open(env).unwrap();
        let (service, handle) = Service::new(engine, lemusync_engine::ServiceConfig::default());
        let thread = service.spawn().unwrap();
        let path = root.path().join("host.sock");
        let server = Server::bind(&path).unwrap();
        let hooks = Arc::new(Slow(Mutex::default()));
        let (quit_tx, _quit_rx) = mpsc::channel(1);
        let task = tokio::spawn(serve_with_timeout(
            server,
            handle.clone(),
            hooks.clone(),
            quit_tx,
            Duration::from_millis(50),
        ));
        let mut c = Client::connect(&path, "test").await.unwrap();
        c.call(Request::Sync { dry_run: true }).await.unwrap();
        assert_eq!(*hooks.0.lock().unwrap(), ["before", "after"]);
        task.abort();
        handle.stop().await;
        tokio::task::spawn_blocking(move || thread.join())
            .await
            .unwrap()
            .unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn shutdown_reaches_the_quit_channel() {
        let root = tempfile::tempdir().unwrap();
        let mut env = EngineEnv::system().unwrap();
        env.locations = Locations::under(root.path());
        env.secrets = Arc::new(MemorySecrets::default());
        env.processes = Arc::new(FakeProbe::default());
        let engine = Engine::open(env).unwrap();
        let (service, handle) = Service::new(engine, lemusync_engine::ServiceConfig::default());
        let thread = service.spawn().unwrap();
        let path = root.path().join("host.sock");
        let server = Server::bind(&path).unwrap();
        let (quit_tx, mut quit_rx) = mpsc::channel(1);
        let task = tokio::spawn(serve(server, handle.clone(), Arc::new(NoHooks), quit_tx));
        let mut c = Client::connect(&path, "test").await.unwrap();
        let _ = c.call(Request::Shutdown).await;
        let heard = tokio::time::timeout(Duration::from_secs(5), quit_rx.recv()).await;
        assert!(matches!(heard, Ok(Some(()))));
        task.abort();
        handle.stop().await;
        tokio::task::spawn_blocking(move || thread.join())
            .await
            .unwrap()
            .unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn hooks_run_around_sync_only() {
        let root = tempfile::tempdir().unwrap();
        let mut env = EngineEnv::system().unwrap();
        env.locations = Locations::under(root.path());
        env.secrets = Arc::new(MemorySecrets::default());
        env.processes = Arc::new(FakeProbe::default());
        let engine = Engine::open(env).unwrap();
        let (service, handle) = Service::new(engine, lemusync_engine::ServiceConfig::default());
        let thread = service.spawn().unwrap();

        let path = root.path().join("host.sock");
        let server = Server::bind(&path).unwrap();
        let hooks = Arc::new(Counting::default());
        let (quit_tx, _quit_rx) = mpsc::channel(1);
        let task = tokio::spawn(serve(server, handle.clone(), hooks.clone(), quit_tx));

        let mut c = Client::connect(&path, "test").await.unwrap();
        c.call(Request::Status).await.unwrap();
        c.call(Request::Games).await.unwrap();
        assert!(hooks.0.lock().unwrap().is_empty());
        c.call(Request::Sync { dry_run: true }).await.unwrap();
        assert_eq!(*hooks.0.lock().unwrap(), ["before:sync", "after:sync"]);

        let mut s = Client::connect(&path, "test").await.unwrap();
        s.call(Request::Subscribe).await.unwrap();
        assert_eq!(hooks.0.lock().unwrap().len(), 2);

        task.abort();
        handle.stop().await;
        tokio::task::spawn_blocking(move || thread.join())
            .await
            .unwrap()
            .unwrap();
    }
}
