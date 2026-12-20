//! The IPC serve loop: accepts clients, runs their requests on the service, streams events
//! and `play` frames. Moved from the daemon so the app's host serves the same way.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use lemusync_api::{ErrorBody, Event, PlayAnswer, Request, Response};
use lemusync_engine::{PlayCall, PlayFrame, ServiceHandle};
use lemusync_ipc::{Incoming, Server};
use tokio::sync::{broadcast, mpsc};

/// What `after` returns.
pub type HookFuture<'a> = Pin<Box<dyn Future<Output = ()> + Send + 'a>>;

/// What `answer` returns.
pub type AnswerFuture<'a> = Pin<Box<dyn Future<Output = Option<Response>> + Send + 'a>>;

/// What `before` returns: a ticket (a held lock) or the answer that refuses the request.
pub type BeforeFuture<'a> =
    Pin<Box<dyn Future<Output = Result<Option<Ticket>, Response>> + Send + 'a>>;

/// Whatever `before` needs kept alive until the request is done (a lock guard). The connection
/// task owns it on its stack, so a drop, cancel or panic releases it.
pub type Ticket = Box<dyn std::any::Any + Send>;

/// How long `before` may run before the request is refused as `busy`.
pub const HOOK_TIMEOUT: Duration = Duration::from_secs(120);

/// Runs around requests that read or write saves (`touches_saves`).
///
/// Hooks are per connection and may overlap across connections, so an implementation that needs
/// exclusion must lock itself (the Android one does). Syncs the service starts by itself never
/// call hooks (Android runs the service with `background: false`, D62). `before` is bounded by
/// [`HOOK_TIMEOUT`]; on expiry or `Err` the request never reaches the engine and the client gets
/// `Response::Error` (`busy` on expiry). The ticket stays with the serve loop until `after`.
pub trait Hooks: Send + Sync {
    /// Before the service runs `req`.
    fn before<'a>(&'a self, req: &'a Request) -> BeforeFuture<'a>;
    /// After the service answered `req`; the ticket is dropped when this returns.
    fn after<'a>(&'a self, req: &'a Request, ticket: Option<Ticket>) -> HookFuture<'a>;
    /// A host-owned answer for `req`, given instead of running it on the service (the daemon
    /// answers `Activity` from its own log, D67). `None`: the service runs it.
    fn answer<'a>(&'a self, _req: &'a Request) -> AnswerFuture<'a> {
        Box::pin(async { None })
    }
    /// Whether a client may stop the engine. The daemon yes; the Android host no.
    fn allows_shutdown(&self) -> bool {
        true
    }
}

/// No hooks: the daemon's.
pub struct NoHooks;

impl Hooks for NoHooks {
    fn before<'a>(&'a self, _: &'a Request) -> BeforeFuture<'a> {
        Box::pin(async { Ok(None) })
    }
    fn after<'a>(&'a self, _: &'a Request, _: Option<Ticket>) -> HookFuture<'a> {
        Box::pin(async {})
    }
}

fn refusal(code: &str, message: &str) -> Response {
    Response::Error(ErrorBody {
        code: code.to_owned(),
        message: message.to_owned(),
        detail: None,
    })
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
        | Request::Devices
        | Request::Activity { .. }
        | Request::ArtPlan { .. }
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
            Request::Shutdown if !hooks.allows_shutdown() => {
                let r = refusal("not_allowed", "this host cannot be stopped by a client");
                if conn.send(&r).await.is_err() {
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
                // A hook answer is bounded like `before`: a stalled read refuses as busy.
                let answered = tokio::time::timeout(hook_timeout, hooks.answer(&other))
                    .await
                    .unwrap_or_else(|_| Some(refusal("busy", "the host is busy; try again")));
                if let Some(r) = answered {
                    if conn.send(&r).await.is_err() {
                        return;
                    }
                    continue;
                }
                // Clone only when hooked: unhooked requests may carry secrets (Join, Init).
                let r = if touches_saves(&other) {
                    match tokio::time::timeout(hook_timeout, hooks.before(&other)).await {
                        Ok(Ok(ticket)) => {
                            // The ticket lives on this stack: a panic or drop releases it.
                            let r = handle.call(other.clone()).await;
                            hooks.after(&other, ticket).await;
                            r
                        }
                        Ok(Err(refused)) => refused,
                        Err(_) => {
                            tracing::warn!("before hook timed out after {hook_timeout:?}");
                            refusal("busy", "another save operation is running; try again")
                        }
                    }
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
        fn before<'a>(&'a self, req: &'a Request) -> BeforeFuture<'a> {
            self.0.lock().unwrap().push(format!("before:{}", name(req)));
            Box::pin(async { Ok(None) })
        }
        fn after<'a>(&'a self, req: &'a Request, _: Option<Ticket>) -> HookFuture<'a> {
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
        fn before<'a>(&'a self, _: &'a Request) -> BeforeFuture<'a> {
            self.0.lock().unwrap().push("before");
            Box::pin(async {
                tokio::time::sleep(Duration::from_secs(3600)).await;
                Ok(None)
            })
        }
        fn after<'a>(&'a self, _: &'a Request, _: Option<Ticket>) -> HookFuture<'a> {
            self.0.lock().unwrap().push("after");
            Box::pin(async {})
        }
    }

    /// Refuses shutdown; its ticket flips a flag when dropped.
    struct Strict(Arc<std::sync::atomic::AtomicBool>);

    struct Flag(Arc<std::sync::atomic::AtomicBool>);
    impl Drop for Flag {
        fn drop(&mut self) {
            self.0.store(true, std::sync::atomic::Ordering::SeqCst);
        }
    }

    impl Hooks for Strict {
        fn before<'a>(&'a self, _: &'a Request) -> BeforeFuture<'a> {
            let t: Ticket = Box::new(Flag(self.0.clone()));
            Box::pin(async move { Ok(Some(t)) })
        }
        fn after<'a>(&'a self, _: &'a Request, _: Option<Ticket>) -> HookFuture<'a> {
            Box::pin(async {})
        }
        fn allows_shutdown(&self) -> bool {
            false
        }
    }

    /// Answers `Activity` itself (after `delay`); records any `before`/`after`.
    struct Answering(Mutex<Vec<String>>, Duration);

    impl Hooks for Answering {
        fn before<'a>(&'a self, _: &'a Request) -> BeforeFuture<'a> {
            self.0.lock().unwrap().push(st("before"));
            Box::pin(async { Ok(None) })
        }
        fn after<'a>(&'a self, _: &'a Request, _: Option<Ticket>) -> HookFuture<'a> {
            self.0.lock().unwrap().push(st("after"));
            Box::pin(async {})
        }
        fn answer<'a>(&'a self, req: &'a Request) -> AnswerFuture<'a> {
            let hit = matches!(req, Request::Activity { .. });
            let delay = self.1;
            Box::pin(async move {
                if !hit {
                    return None;
                }
                tokio::time::sleep(delay).await;
                Some(Response::Activity(lemusync_api::ActivityReport {
                    api_version: lemusync_api::API_VERSION,
                    entries: vec![],
                }))
            })
        }
    }

    fn activity() -> Request {
        Request::Activity {
            limit: 5,
            since_ms: None,
            kind: None,
        }
    }

    type Rig = (
        tempfile::TempDir,
        std::path::PathBuf,
        ServiceHandle,
        tokio::task::JoinHandle<()>,
        std::thread::JoinHandle<Engine>,
        mpsc::Receiver<()>,
    );

    fn rig(hooks: Arc<dyn Hooks>, timeout: Duration) -> Rig {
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
        let (quit_tx, quit_rx) = mpsc::channel(1);
        let task = tokio::spawn(serve_with_timeout(
            server,
            handle.clone(),
            hooks,
            quit_tx,
            timeout,
        ));
        (root, path, handle, task, thread, quit_rx)
    }

    fn code(r: &Response) -> &str {
        match r {
            Response::Error(e) => &e.code,
            _ => "",
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_before_past_the_timeout_is_busy_and_the_engine_sees_nothing() {
        let hooks = Arc::new(Slow(Mutex::default()));
        let (_root, path, handle, task, thread, _q) = rig(hooks.clone(), Duration::from_millis(50));
        let mut c = Client::connect(&path, "test").await.unwrap();
        let r = c.call(Request::Sync { dry_run: true }).await.unwrap();
        assert_eq!(code(&r), "busy");
        assert_eq!(*hooks.0.lock().unwrap(), ["before"]);
        task.abort();
        handle.stop().await;
        tokio::task::spawn_blocking(move || thread.join())
            .await
            .unwrap()
            .unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_ticket_is_released_after_the_request_and_shutdown_can_be_refused() {
        let dropped = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (_root, path, handle, task, thread, mut quit) =
            rig(Arc::new(Strict(dropped.clone())), HOOK_TIMEOUT);
        let mut c = Client::connect(&path, "test").await.unwrap();
        c.call(Request::Sync { dry_run: true }).await.unwrap();
        assert!(dropped.load(std::sync::atomic::Ordering::SeqCst));
        let r = c.call(Request::Shutdown).await.unwrap();
        assert_eq!(code(&r), "not_allowed");
        assert!(quit.try_recv().is_err());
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

    #[tokio::test(flavor = "multi_thread")]
    async fn a_hook_answer_skips_the_engine_and_the_connection_survives() {
        let hooks = Arc::new(Answering(Mutex::default(), Duration::ZERO));
        let (_root, path, handle, task, thread, _q) = rig(hooks.clone(), HOOK_TIMEOUT);
        let mut c = Client::connect(&path, "test").await.unwrap();
        let r = c.call(activity()).await.unwrap();
        assert!(matches!(r, Response::Activity(_)), "{r:?}");
        let r = c.call(Request::Status).await.unwrap();
        assert!(matches!(r, Response::Status(_)), "{r:?}");
        assert!(hooks.0.lock().unwrap().is_empty());
        task.abort();
        handle.stop().await;
        tokio::task::spawn_blocking(move || thread.join())
            .await
            .unwrap()
            .unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_hook_answer_past_the_timeout_is_busy() {
        let hooks = Arc::new(Answering(Mutex::default(), Duration::from_secs(5)));
        let (_root, path, handle, task, thread, _q) = rig(hooks, Duration::from_millis(50));
        let mut c = Client::connect(&path, "test").await.unwrap();
        let r = c.call(activity()).await.unwrap();
        assert_eq!(code(&r), "busy");
        task.abort();
        handle.stop().await;
        tokio::task::spawn_blocking(move || thread.join())
            .await
            .unwrap()
            .unwrap();
    }
}
