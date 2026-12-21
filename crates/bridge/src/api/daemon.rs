//! The daemon link for Dart: thin wrappers over `crate::link`. Each FRB fn is one line over a
//! `*_at` fn that takes the socket path, so tests never touch the user's own socket.
//! Spec: docs/specs/ui/app-shell.md (Code, Data flow).

use std::sync::Arc;

use flutter_rust_bridge::frb;
use tokio::sync::Notify;

use crate::frb_generated::StreamSink;
use crate::link::play::Answerer;
use crate::link::{
    Link, activity, art, art_root, calls, config, devices, doctor, flows, play, setup, watch,
};
use lemusync_api::Secret;
use zeroize::Zeroizing;

pub use crate::link::activity_model::*;
pub use crate::link::art_model::*;
pub use crate::link::calls::SyncNow;
pub use crate::link::config_model::*;
pub use crate::link::devices_model::*;
pub use crate::link::doctor_model::HealthCheckDto;
pub use crate::link::flow_model::*;
pub use crate::link::model::*;
pub use crate::link::play::PlayUpdate;
pub use crate::link::setup_model::*;

/// One watch of the daemon. Dart makes it, starts the event stream with [`WatchHandle::watch`]
/// and calls [`WatchHandle::stop`] when it stops listening. (A fn that takes a `StreamSink`
/// cannot also return the handle through FRB, so the handle owns the stream.)
#[frb(opaque)]
pub struct WatchHandle {
    stop: Arc<Notify>,
}

impl WatchHandle {
    #[frb(sync)]
    #[must_use]
    #[allow(
        clippy::new_without_default,
        reason = "FRB constructor, not a Default value"
    )]
    pub fn new() -> WatchHandle {
        WatchHandle {
            stop: Arc::new(Notify::new()),
        }
    }

    /// Starts watching the daemon; events go to `sink` until [`WatchHandle::stop`] or until
    /// the listener is gone. Returns at once.
    pub fn watch(&self, sink: StreamSink<LinkEvent>) {
        watch_at(Link::default_socket(), Arc::clone(&self.stop), move |e| {
            sink.add(e).is_ok()
        });
    }

    /// Ends the watch task at once. `notify_one` keeps the permit if the task is between
    /// waits, so a stop is never lost.
    pub fn stop(&self) {
        self.stop.notify_one();
    }
}

/// The daemon's state right now. Never fails: "not running" is a value.
pub async fn snapshot() -> Snapshot {
    snapshot_at(&Link::default_socket()).await
}

/// The game library, or `None` on any error.
pub async fn games() -> Option<GamesDto> {
    games_at(&Link::default_socket()).await
}

/// Asks the daemon to sync now.
pub async fn sync_now() -> SyncNow {
    sync_now_at(&Link::default_socket()).await
}

/// One play session (3c). Dart makes it, starts it with [`PlayHandle::play`], answers its
/// questions with [`PlayHandle::answer`] and calls [`PlayHandle::stop`] when it stops
/// listening. One session per handle.
#[frb(opaque)]
pub struct PlayHandle {
    stop: Arc<Notify>,
    answerer: Arc<std::sync::Mutex<Option<Answerer>>>,
}

impl PlayHandle {
    #[frb(sync)]
    #[must_use]
    #[allow(
        clippy::new_without_default,
        reason = "FRB constructor, not a Default value"
    )]
    pub fn new() -> PlayHandle {
        PlayHandle {
            stop: Arc::new(Notify::new()),
            answerer: Arc::default(),
        }
    }

    /// Starts the session; updates go to `sink` until it ends, [`PlayHandle::stop`] or the
    /// listener is gone. Returns at once.
    pub fn play(
        &self,
        player: String,
        emulator: String,
        game: String,
        sink: StreamSink<PlayUpdate>,
    ) {
        self.play_at(Link::default_socket(), player, emulator, game, move |u| {
            sink.add(u).is_ok()
        });
    }

    /// Answers the question the session is waiting on; `false` when no session runs.
    #[frb(sync)]
    pub fn answer(&self, answer: PlayAnswerDto) -> bool {
        self.answerer
            .lock()
            .map(|a| a.as_ref().is_some_and(|a| a.answer(answer)))
            .unwrap_or(false)
    }

    /// Ends the session's link at once (the daemon keeps a running game's session).
    pub fn stop(&self) {
        self.stop.notify_one();
    }

    fn play_at(
        &self,
        link: Link,
        player: String,
        emulator: String,
        game: String,
        mut emit: impl FnMut(PlayUpdate) -> bool + Send + 'static,
    ) {
        let rt = match crate::link::runtime() {
            Ok(rt) => rt,
            Err(e) => {
                emit(PlayUpdate::Failed(ConnectionState::Failed {
                    code: "runtime".into(),
                    message: e.to_string(),
                }));
                return;
            }
        };
        let (mut rx, answerer) = {
            let _in_rt = rt.enter();
            play::start(link, player, emulator, game)
        };
        if let Ok(mut slot) = self.answerer.lock() {
            *slot = Some(answerer);
        }
        let (stop, slot) = (Arc::clone(&self.stop), Arc::clone(&self.answerer));
        rt.spawn(async move {
            loop {
                tokio::select! {
                    u = rx.recv() => {
                        if !u.is_some_and(&mut emit) {
                            break;
                        }
                    }
                    () = stop.notified() => break,
                }
            }
            // Dropping `rx` (and the answerer) ends the session's connection.
            if let Ok(mut a) = slot.lock() {
                a.take();
            }
        });
    }
}

/// The versions of one player's stream of a game.
///
/// # Errors
/// The connection state when the call could not be answered (`Failed` with the daemon's code).
pub async fn history(
    player: String,
    emulator: String,
    game: String,
) -> Result<HistoryDto, ConnectionState> {
    flows::history(&Link::default_socket(), &player, &emulator, &game).await
}

/// Every conflicted stream.
///
/// # Errors
/// As [`history`].
pub async fn conflicts() -> Result<Vec<ConflictDto>, ConnectionState> {
    flows::conflicts(&Link::default_socket()).await
}

/// Every lease in the repo.
///
/// # Errors
/// As [`history`].
pub async fn leases() -> Result<Vec<LeaseDto>, ConnectionState> {
    flows::leases(&Link::default_socket()).await
}

/// Restores a version or a local backup; the current save is backed up first.
///
/// # Errors
/// As [`history`].
pub async fn restore(
    player: String,
    emulator: String,
    game: String,
    what: String,
) -> Result<MovedDto, ConnectionState> {
    flows::restore(&Link::default_socket(), &player, &emulator, &game, &what).await
}

/// Resolves a conflict by keeping one head.
///
/// # Errors
/// As [`history`].
pub async fn resolve(
    player: String,
    emulator: String,
    game: String,
    keep: String,
) -> Result<MovedDto, ConnectionState> {
    flows::resolve(&Link::default_socket(), &player, &emulator, &game, &keep).await
}

/// Releases this device's leases on a game; how many.
///
/// # Errors
/// As [`history`].
pub async fn lease_release(game: String) -> Result<u32, ConnectionState> {
    flows::lease_release(&Link::default_socket(), &game).await
}

/// Every device of the repo, this device first.
///
/// # Errors
/// As [`history`].
pub async fn devices() -> Result<Vec<DeviceDto>, ConnectionState> {
    devices::devices(&Link::default_socket()).await
}

/// The storage health checks (keystore, backend, repo) from the daemon's doctor, for
/// Settings > Storage's "Test connection". No detail text crosses.
///
/// # Errors
/// As [`history`].
pub async fn doctor() -> Result<Vec<HealthCheckDto>, ConnectionState> {
    doctor::doctor(&Link::default_socket()).await
}

/// The activity log, newest first: at most `limit` entries (clamped to 1..=1000), from
/// `since_ms` on, of one `kind` when given.
///
/// # Errors
/// As [`history`].
pub async fn activity(
    limit: u32,
    since_ms: Option<u64>,
    kind: Option<ActivityKindDto>,
) -> Result<Vec<ActivityEntryDto>, ConnectionState> {
    activity::activity(&Link::default_socket(), limit, since_ms, kind).await
}

/// One config value as JSON text.
///
/// # Errors
/// As [`history`].
pub async fn config_get(key: String) -> Result<ConfigValueDto, ConnectionState> {
    config::get(&Link::default_socket(), &key).await
}

/// Every config value.
///
/// # Errors
/// As [`history`].
pub async fn config_list() -> Result<Vec<ConfigEntryDto>, ConnectionState> {
    config::list(&Link::default_socket()).await
}

/// Sets a config key; the daemon validates it.
///
/// # Errors
/// As [`history`].
pub async fn config_set(key: String, values: Vec<String>) -> Result<(), ConnectionState> {
    config::set(&Link::default_socket(), &key, values).await
}

/// Removes a config key (back to its default).
///
/// # Errors
/// As [`history`].
pub async fn config_unset(key: String) -> Result<(), ConnectionState> {
    config::unset(&Link::default_socket(), &key).await
}

fn art_failed(e: &lemusync_engine::EngineError) -> ConnectionState {
    ConnectionState::Failed {
        code: e.code().into(),
        message: e.to_string(),
    }
}

/// The game of an art call: both parts or neither.
fn art_game<'a>(emulator: Option<&'a str>, key: Option<&'a str>) -> Option<(&'a str, &'a str)> {
    emulator.zip(key)
}

/// Downloads game art on this device: every game's automatic image, or with `all` every
/// candidate. `emulator` and `key` together limit it to one game. The daemon only plans; the
/// downloads run here, with no timeout around them.
///
/// # Errors
/// As [`history`], with the `art_*` codes (`art_download_off` while the setting is not `true`).
pub async fn art_fetch(
    emulator: Option<String>,
    key: Option<String>,
    all: bool,
) -> Result<ArtFetchDto, ConnectionState> {
    let root = art_root().map_err(|e| art_failed(&e))?;
    let fetcher = lemusync_engine::art::HttpFetcher::new().map_err(|e| art_failed(&e))?;
    let game = art_game(emulator.as_deref(), key.as_deref());
    art::fetch(&Link::default_socket(), &root, &fetcher, game, all).await
}

/// The images on disk for one game, and the selected one. No network.
///
/// # Errors
/// As [`art_fetch`].
pub async fn art_listing(
    emulator: String,
    key: String,
    banner: bool,
) -> Result<ArtListingDto, ConnectionState> {
    let root = art_root().map_err(|e| art_failed(&e))?;
    art::listing_of(&Link::default_socket(), &root, &emulator, &key, banner).await
}

/// Imports the user's own image for a game and picks it.
///
/// # Errors
/// As [`art_fetch`]; `art_bad_image`, `art_too_large` and `art_not_found` for the file.
pub async fn art_import(
    emulator: String,
    key: String,
    path: String,
    banner: bool,
) -> Result<(), ConnectionState> {
    let root = art_root().map_err(|e| art_failed(&e))?;
    art::import(
        &Link::default_socket(),
        &root,
        &emulator,
        &key,
        &path,
        banner,
    )
    .await
}

/// Picks an image for a game (`id`: a candidate id or `custom`), or `None` for automatic.
///
/// # Errors
/// As [`art_fetch`].
pub async fn art_choose(
    emulator: String,
    key: String,
    id: Option<String>,
    banner: bool,
) -> Result<(), ConnectionState> {
    let root = art_root().map_err(|e| art_failed(&e))?;
    art::choose(
        &Link::default_socket(),
        &root,
        &emulator,
        &key,
        id.as_deref(),
        banner,
    )
    .await
}

fn secret(text: String) -> Secret {
    Secret::new(Zeroizing::new(text))
}

/// Creates the repo with a new passphrase (setup). The recovery key in the result is shown
/// once and never stored by the app.
///
/// # Errors
/// As [`history`].
pub async fn init(passphrase: String) -> Result<InitDto, ConnectionState> {
    let passphrase = secret(passphrase);
    setup::init(&Link::default_socket(), passphrase).await
}

/// Unlocks an existing repo with its passphrase; returns this device's name.
///
/// # Errors
/// As [`history`].
pub async fn join_passphrase(passphrase: String) -> Result<String, ConnectionState> {
    let passphrase = secret(passphrase);
    setup::join_passphrase(&Link::default_socket(), passphrase).await
}

/// Unlocks an existing repo with its recovery key; returns this device's name.
///
/// # Errors
/// As [`history`].
pub async fn join_recovery(recovery_key: String) -> Result<String, ConnectionState> {
    let recovery_key = secret(recovery_key);
    setup::join_recovery(&Link::default_socket(), recovery_key).await
}

/// Uses a local folder as the storage.
///
/// # Errors
/// As [`history`].
pub async fn backend_add_fs(path: String) -> Result<(), ConnectionState> {
    setup::backend_add_fs(&Link::default_socket(), &path).await
}

/// Uses an S3-compatible bucket as the storage; the daemon probes it.
///
/// # Errors
/// As [`history`].
pub async fn backend_add_s3(
    endpoint: String,
    bucket: String,
    region: String,
    access_key_id: String,
    secret_access_key: String,
) -> Result<(), ConnectionState> {
    let secret_access_key = secret(secret_access_key);
    setup::backend_add_s3(
        &Link::default_socket(),
        &endpoint,
        &bucket,
        &region,
        &access_key_id,
        secret_access_key,
    )
    .await
}

/// Grants a folder the user picked; returns the path the daemon stored.
///
/// # Errors
/// As [`history`].
pub async fn grant_add(path: String) -> Result<String, ConnectionState> {
    setup::grant_add(&Link::default_socket(), &path).await
}

/// Looks for emulator installs, accounts and saves.
///
/// # Errors
/// As [`history`].
pub async fn scan() -> Result<ScanDto, ConnectionState> {
    setup::scan(&Link::default_socket()).await
}

/// Adds a player.
///
/// # Errors
/// As [`history`].
pub async fn players_add(name: String) -> Result<(), ConnectionState> {
    setup::players_add(&Link::default_socket(), &name).await
}

/// Maps an emulator account to a player.
///
/// # Errors
/// As [`history`].
pub async fn accounts_map(
    player: String,
    emulator: String,
    account: String,
    choice: MapChoiceDto,
) -> Result<MapOutcomeDto, ConnectionState> {
    setup::accounts_map(
        &Link::default_socket(),
        &player,
        &emulator,
        &account,
        choice,
    )
    .await
}

/// Tells the daemon the user confirmed the first sync on this device.
///
/// # Errors
/// As [`history`].
pub async fn confirm_first_sync() -> Result<(), ConnectionState> {
    setup::confirm_first_sync(&Link::default_socket()).await
}

fn watch_at(
    link: Link,
    stop: Arc<Notify>,
    mut emit: impl FnMut(LinkEvent) -> bool + Send + 'static,
) {
    match crate::link::runtime() {
        Ok(rt) => {
            rt.spawn(watch::run(link, stop, emit));
        }
        Err(e) => {
            // No worker thread: say so once; the app shows the failure.
            emit(LinkEvent::Connection(ConnectionState::Failed {
                code: "runtime".into(),
                message: e.to_string(),
            }));
        }
    }
}

async fn snapshot_at(link: &Link) -> Snapshot {
    calls::status(link).await
}

async fn games_at(link: &Link) -> Option<GamesDto> {
    calls::games(link).await.ok()
}

async fn sync_now_at(link: &Link) -> SyncNow {
    calls::sync_now(link).await
}

// These tests reach a daemon socket path; Windows IPC is Phase 2 Task 11.
#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::link::model::ConnectionState;

    #[tokio::test]
    async fn snapshot_without_a_daemon_reads_not_running() {
        let dir = tempfile::tempdir().expect("tempdir");
        let snap = snapshot_at(&Link::at(dir.path().join("daemon.sock"))).await;
        assert_eq!(snap.connection, ConnectionState::NotRunning);
        assert!(snap.status.is_none());
    }

    #[tokio::test]
    async fn games_without_a_daemon_is_none() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert!(
            games_at(&Link::at(dir.path().join("daemon.sock")))
                .await
                .is_none()
        );
    }

    #[tokio::test]
    async fn sync_now_without_a_daemon_is_not_running() {
        let dir = tempfile::tempdir().expect("tempdir");
        let out = sync_now_at(&Link::at(dir.path().join("daemon.sock"))).await;
        assert_eq!(out, SyncNow::NotRunning);
    }

    #[test]
    fn a_play_without_a_daemon_fails_and_then_takes_no_answer() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (tx, rx) = std::sync::mpsc::channel();
        let handle = PlayHandle::new();
        handle.play_at(
            Link::at(dir.path().join("daemon.sock")),
            "Ana".into(),
            "cemu".into(),
            "aa".into(),
            move |u| tx.send(u).is_ok(),
        );
        let first = rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("update");
        assert_eq!(first, PlayUpdate::Failed(ConnectionState::NotRunning));
        // The forwarder ends with the session, dropping `emit` and the answerer.
        assert_eq!(
            rx.recv_timeout(std::time::Duration::from_secs(5)),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected)
        );
        assert!(!handle.answer(PlayAnswerDto::Wait));
    }

    #[test]
    fn stop_ends_a_play_on_a_question_and_the_daemon_sees_the_hang_up() {
        use crate::link::fake::{Fake, PlayStep, Script};
        use lemusync_api::{PlayQuestion, Response};
        let rt = crate::link::runtime().expect("runtime");
        let fake = {
            let _in = rt.enter();
            Fake::start(Script {
                play: vec![
                    PlayStep::Send(Box::new(Response::Prompt(PlayQuestion::Lease {
                        by: "pc".into(),
                        ago_s: 1,
                        stale: false,
                    }))),
                    PlayStep::Read,
                ],
                ..Script::default()
            })
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let handle = PlayHandle::new();
        handle.play_at(
            fake.link.clone(),
            "Ana".into(),
            "cemu".into(),
            "aa".into(),
            move |u| tx.send(u).is_ok(),
        );
        let first = rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("update");
        assert!(matches!(first, PlayUpdate::Question(_)));
        handle.stop();
        assert_eq!(
            rx.recv_timeout(std::time::Duration::from_secs(5)),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected)
        );
        for _ in 0..500 {
            if fake.log().contains(&"eof") {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert!(fake.log().contains(&"eof"), "{:?}", fake.log());
        assert!(!handle.answer(PlayAnswerDto::Wait), "the session is over");
    }

    #[test]
    fn stop_ends_a_started_watch() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (tx, rx) = std::sync::mpsc::channel();
        let handle = WatchHandle::new();
        watch_at(
            Link::at(dir.path().join("daemon.sock")),
            Arc::clone(&handle.stop),
            move |e| tx.send(e).is_ok(),
        );
        // No daemon: the watcher announces NotRunning and backs off.
        let first = rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("event");
        assert!(matches!(
            first,
            LinkEvent::Connection(ConnectionState::NotRunning)
        ));
        handle.stop();
        // The task ends, dropping `emit` and with it the sender.
        assert_eq!(
            rx.recv_timeout(std::time::Duration::from_secs(5)),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected)
        );
    }
}
