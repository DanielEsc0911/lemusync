//! The daemon's run loop around the engine service: the IPC server, the tray, notifications
//! and sleep hooks (architecture §Process model, reliability §Sleep and resume).
//!
//! The engine runs on its own thread (`Service::spawn`); everything here talks to it through
//! a [`ServiceHandle`]. This loop maps the status model onto the tray view and events onto
//! coalesced notices, turns tray clicks into requests, and acknowledges a suspend only after
//! the service checkpointed (within 4 s).

use std::future::Future;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use std::collections::HashMap;

use lemusync_api::{
    ErrorBody, ErrorKind as ApiErrorKind, Event, GamesReport, Request, Response, Session, Status,
    StatusReport, StatusState,
};
use lemusync_engine::{NotificationSettings, ServiceHandle};
use lemusync_ipc::Server;
use tokio::sync::{broadcast, mpsc};

use crate::activity::{ActivityLog, new_entry};
use crate::i18n::{I18n, s as fs};
use crate::notices::{Coalescer, NoticeEvent, allowed, notice};
use crate::platform::{
    AppCloser, IdleGuard, NoticeId, Notifier, Power, RecentItem, SleepEdge, Tray, TrayAction,
    start_app_closer, start_notifier, start_power, start_tray,
};
use crate::view::{ErrorKind, SessionInput, StatusInput, ViewState, tray_view};
use lemusync_api::{ActivityEntry, ActivityKind, ConfigOp};

/// The whole suspend checkpoint, ack included (reliability §Sleep and resume: logind's
/// `InhibitDelayMaxUSec` is 5 s by default).
pub const SUSPEND_BUDGET: Duration = Duration::from_secs(4);

/// Desktop presence. `None` in `--headless` mode.
pub struct Desktop {
    pub tray: Box<dyn Tray>,
    pub tray_actions: mpsc::Receiver<TrayAction>,
    pub notifier: Box<dyn Notifier>,
    pub notice_actions: mpsc::Receiver<(NoticeId, String)>,
    pub power: Box<dyn Power>,
    pub app: Box<dyn AppCloser>,
}

impl Desktop {
    /// The platform's tray, notifier and power hooks. Must run inside a tokio runtime.
    #[must_use]
    pub fn start() -> Self {
        let (tray_tx, tray_actions) = mpsc::channel(16);
        let (notice_tx, notice_actions) = mpsc::channel(16);
        Self {
            tray: start_tray(tray_tx),
            tray_actions,
            notifier: start_notifier(notice_tx),
            notice_actions,
            power: start_power(),
            app: start_app_closer(),
        }
    }
}

/// `lemusync_api::Status` → the tray's local input (`view` doesn't know the wire types).
#[must_use]
pub fn status_input(s: &Status) -> StatusInput {
    let state = match s.state {
        StatusState::Synced => ViewState::Synced,
        StatusState::Scanning => ViewState::Scanning,
        StatusState::Syncing => ViewState::Syncing,
        StatusState::Paused => ViewState::Paused,
        StatusState::Offline => ViewState::Offline,
        StatusState::Attention => ViewState::Attention,
        StatusState::Error => ViewState::Error(match s.error {
            Some(ApiErrorKind::Auth) => ErrorKind::Auth,
            Some(ApiErrorKind::Quota) => ErrorKind::Quota,
            Some(ApiErrorKind::Permission) => ErrorKind::Permission,
            Some(ApiErrorKind::NotSetUp) => ErrorKind::NotSetUp,
            Some(ApiErrorKind::Config) | None => ErrorKind::Config,
        }),
    };
    let mut input = StatusInput::new(state);
    input.uploads = s.uploads;
    input.downloads = s.downloads;
    input.queued = s.queued;
    input.conflicts = s.conflicts;
    input.foreign_leases = s.foreign_leases;
    input.paused = state == ViewState::Paused || s.paused_until_ms.is_some();
    input
}

/// `lemusync_api::Session` → the tray's session overlay.
#[must_use]
pub fn session_input(s: &Session) -> SessionInput {
    SessionInput {
        game: s.name.clone().unwrap_or_else(|| s.game.clone()),
        player: s.player.clone(),
    }
}

/// What an event asks the player, with its coalescing key and kind.
#[must_use]
pub fn notice_for(e: &Event, last: Option<&Status>) -> Option<(String, &'static str, NoticeEvent)> {
    let stream = |p: &str, e: &str, g: &str| format!("{p}/{e}/{g}");
    match e {
        Event::ConflictDetected(c) => Some((
            stream(&c.player, &c.emulator, &c.game),
            "conflict",
            NoticeEvent::Conflict {
                game: c.name.clone().unwrap_or_else(|| c.game.clone()),
            },
        )),
        Event::LeaseWarning(l) if l.live && !l.ours => Some((
            stream(&l.player, &l.emulator, &l.game),
            "lease",
            NoticeEvent::ForeignLease {
                game: l.game.clone(),
                device: l.device.clone(),
            },
        )),
        Event::RemoteNewer(n) => Some((
            stream(&n.player, &n.emulator, &n.game),
            "remote_newer",
            NoticeEvent::RemoteNewer {
                game: n.name.clone().unwrap_or_else(|| n.game.clone()),
                device: n.device.clone(),
                emulator: n.emulator.clone(),
            },
        )),
        Event::StatusChanged(s) if s.error != last.and_then(|l| l.error) => match s.error {
            Some(ApiErrorKind::Auth) => Some((String::new(), "auth", NoticeEvent::AuthError)),
            Some(ApiErrorKind::Quota) => Some((String::new(), "quota", NoticeEvent::QuotaError)),
            _ => None,
        },
        _ => None,
    }
}

/// What the activity recorder remembers between events (D67).
#[derive(Default)]
pub struct ActivityState {
    /// The last `last_sync_ms` seen; a change means a run finished.
    logged_sync: Option<u64>,
    /// Streams that really moved data (uploading or downloading) since that run finished.
    transfers: Vec<(String, String, String)>,
}

impl ActivityState {
    /// Starts from the status at startup: a persisted `last_sync_ms` is not a new sync.
    #[must_use]
    pub fn new(last_sync_ms: Option<u64>) -> Self {
        Self {
            logged_sync: last_sync_ms,
            transfers: Vec::new(),
        }
    }
}

/// The activity entry an event stands for, if any (D67). `restore` and `resolve` have no
/// event today and stay unmapped. A `sync` entry is one finished run (`last_sync_ms` changing)
/// that transferred something (`st.transfers`); idle runs log nothing. Updates `st`.
#[must_use]
pub fn activity_for(e: &Event, st: &mut ActivityState, now: u64) -> Option<ActivityEntry> {
    match e {
        Event::ConflictDetected(c) => {
            let mut a = new_entry(ActivityKind::Conflict, now);
            a.game = Some(c.name.clone().unwrap_or_else(|| c.game.clone()));
            a.emulator = Some(c.emulator.clone());
            a.player = Some(c.player.clone());
            Some(a)
        }
        Event::Error(b) => {
            let mut a = new_entry(ActivityKind::Error, now);
            a.code = Some(b.code.clone());
            a.detail = Some(b.message.clone());
            Some(a)
        }
        Event::TransferProgress(p) => {
            if p.phase != lemusync_api::TransferPhase::Checking {
                let k = (p.player.clone(), p.emulator.clone(), p.game.clone());
                if !st.transfers.contains(&k) {
                    st.transfers.push(k);
                }
            }
            None
        }
        Event::StatusChanged(s) if s.last_sync_ms != st.logged_sync => {
            st.logged_sync = s.last_sync_ms;
            let moved = std::mem::take(&mut st.transfers);
            let ts = s.last_sync_ms?;
            if moved.is_empty() {
                return None;
            }
            let mut a = new_entry(ActivityKind::Sync, ts);
            if let [(player, emulator, game)] = moved.as_slice() {
                a.player = Some(player.clone());
                a.emulator = Some(emulator.clone());
                a.game = Some(game.clone());
            }
            Some(a)
        }
        _ => None,
    }
}

fn record_activity(log: &ActivityLog, e: &Event, st: &mut ActivityState) {
    if let Some(a) = activity_for(e, st, now_ms()) {
        log.append(a);
    }
}

/// The request a tray click means; `None` for `CloseApp` and `OpenLibrary` (handled locally). "Play" is launcher mode with the
/// non-interactive policy: a held lease or a conflict becomes a notification, nothing
/// launches.
#[must_use]
pub fn tray_request(a: &TrayAction, now_ms: u64) -> Option<Request> {
    match a {
        TrayAction::SyncNow => Some(Request::Sync { dry_run: false }),
        TrayAction::Pause1h => Some(Request::Pause {
            until_ms: Some(now_ms.saturating_add(60 * 60_000)),
        }),
        TrayAction::PauseUntilResume => Some(Request::Pause { until_ms: None }),
        TrayAction::Resume => Some(Request::Resume),
        TrayAction::Play(r) => {
            let (player, emulator, game) = parse_play_ref(r)?;
            Some(Request::Play {
                player,
                emulator,
                game,
                args: Vec::new(),
            })
        }
        TrayAction::CloseApp | TrayAction::OpenLibrary => None,
    }
}

/// Separates the parts of a "Play" item's id (unit separator: never in a name).
const SEP: char = '\u{1f}';

fn play_ref(player: &str, emulator: &str, game: &str) -> String {
    format!("{player}{SEP}{emulator}{SEP}{game}")
}

fn parse_play_ref(r: &str) -> Option<(String, String, String)> {
    let mut parts = r.split(SEP);
    let (p, e, g) = (parts.next()?, parts.next()?, parts.next()?);
    parts
        .next()
        .is_none()
        .then(|| (p.to_owned(), e.to_owned(), g.to_owned()))
}

/// The tray's "Play" items, newest play first: every synced game of each player (one item for
/// a game's several save streams), so the user sees why one can't be played. A game this device has no file for (see `launchable`) is listed disabled,
/// with a hint. Streams with no known last version go last, then by label. The player is in the
/// label when there are several. The order and the cap are `lemusync_engine::recent`'s; this
/// only builds the localised labels and the ids.
#[must_use]
pub fn recent_games(status: &StatusReport, games: &GamesReport, t: &I18n) -> Vec<RecentItem> {
    let many = status.players.len() > 1;
    lemusync_engine::recent(status, games)
        .into_iter()
        .map(|i| {
            let name = i.name.unwrap_or_else(|| i.game.clone());
            let mut label = if many {
                format!("{name} · {}", i.player)
            } else {
                name
            };
            if !i.launchable {
                label = format!("{label} ({})", t.t("tray-recent-no-file", &[]));
            }
            RecentItem {
                // The game, not the stream: a Dolphin game plays all its saves (D59).
                id: play_ref(&i.player, &i.emulator, &i.key),
                label,
                launchable: i.launchable,
            }
        })
        .collect()
}

/// A failed tray "Play" as a notice: a held lease and a conflict get their own (the lease one
/// offers "Wait"); anything else says why in the player's language.
#[must_use]
pub fn play_failed(game: &str, e: &ErrorBody, t: &I18n) -> NoticeEvent {
    let detail = e.detail.clone().unwrap_or_default();
    match e.code.as_str() {
        "lease_held" => NoticeEvent::ForeignLease {
            game: game.to_owned(),
            device: detail,
        },
        "needs_decision" => NoticeEvent::Conflict {
            game: game.to_owned(),
        },
        code => {
            let (key, data) = detail.split_once(':').unwrap_or((detail.as_str(), ""));
            let reason = t
                .get(&format!("error-{code}-{key}"), &[("detail", fs(data))])
                .or_else(|| t.get(&format!("error-{code}"), &[("detail", fs(detail.clone()))]))
                .unwrap_or_else(|| e.message.clone());
            NoticeEvent::PlayFailed {
                game: game.to_owned(),
                reason,
            }
        }
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// `(player, emulator, game)`.
type Stream = (String, String, String);

/// How often "Wait" checks whether a foreign lease is gone, and for how long at most.
const WAIT_POLL: Duration = Duration::from_secs(30);
const WAIT_MAX: Duration = Duration::from_hours(12);

/// After "Wait" on a foreign-lease notice: polls `lease_status` until no other device holds a
/// live lease on the stream, then sends `LeaseFree`.
async fn wait_for_lease(
    handle: ServiceHandle,
    stream: Stream,
    game: String,
    out: mpsc::Sender<(NoticeEvent, Option<Stream>)>,
    poll: Duration,
) {
    let end = tokio::time::Instant::now() + WAIT_MAX;
    while tokio::time::Instant::now() < end {
        if let Response::LeaseStatus(l) = handle.call(Request::LeaseStatus).await {
            let held = l.value.iter().any(|l| {
                l.live
                    && !l.ours
                    && (&l.player, &l.emulator, &l.game) == (&stream.0, &stream.1, &stream.2)
            });
            if !held {
                let _ = out.send((NoticeEvent::LeaseFree { game }, None)).await;
                return;
            }
        }
        tokio::time::sleep(poll).await;
    }
}

/// How long the loop waits for `notifications.*` before using the last known settings. The
/// service queues requests while it syncs, and a conflict notice arrives mid-sync, so the loop
/// must never wait for the whole sync (B3).
const SETTINGS_WAIT: Duration = Duration::from_millis(200);

/// The current `notifications.*` (D69), asked of the service when a notice is about to be
/// shown (rare), so `config set` applies without a restart and the loop does no file I/O.
async fn notification_settings(
    handle: &ServiceHandle,
    last: &mut NotificationSettings,
) -> NotificationSettings {
    let ask = handle.call(Request::Config(ConfigOp::Get {
        key: "notifications".into(),
    }));
    settings_or_last(ask, last).await
}

/// The answer of `ask` within [`SETTINGS_WAIT`], remembered in `last`; a late or bad answer
/// gives `last` (the defaults until a read succeeds: a conflict notice is never lost to a
/// config error, B3).
async fn settings_or_last(
    ask: impl std::future::Future<Output = Response>,
    last: &mut NotificationSettings,
) -> NotificationSettings {
    if let Ok(Response::ConfigValue(v)) = tokio::time::timeout(SETTINGS_WAIT, ask).await
        && let Ok(s) = serde_json::from_value(v)
    {
        *last = s;
    }
    *last
}

/// The settings for `e`: read only when `e` would show a notice, else the last known unused.
async fn settings_for(
    handle: &ServiceHandle,
    e: &Event,
    status: &Status,
    last: &mut NotificationSettings,
) -> NotificationSettings {
    if notice_for(e, Some(status)).is_some() {
        notification_settings(handle, last).await
    } else {
        *last
    }
}

/// Shows a notice a background task raised, unless `notifications.*` silences it.
async fn show_own(
    presence: Option<&mut Presence>,
    handle: &ServiceHandle,
    last: &mut NotificationSettings,
    ev: NoticeEvent,
    stream: Option<Stream>,
) {
    if let Some(p) = presence
        && allowed(&notification_settings(handle, last).await, &ev)
    {
        let id = p.notifier.notify(notice(&ev, &p.i18n));
        if let (NoticeEvent::ForeignLease { game, .. }, Some(stream)) = (&ev, stream) {
            p.waitable.insert(id, (stream, game.clone()));
        }
    }
}

/// Fetches the tray's "Play" items.
async fn fetch_recent(
    handle: ServiceHandle,
    lang: &'static str,
    out: mpsc::Sender<Vec<RecentItem>>,
) {
    let (Response::Status(st), Response::Games(g)) = (
        handle.call(Request::Status).await,
        handle.call(Request::Games).await,
    ) else {
        return;
    };
    let items = recent_games(&st, &g, &I18n::new(lang)); // not `Send`: gone before the await
    let _ = out.send(items).await;
}

/// Desktop state the loop keeps between events.
struct Presence {
    tray: Box<dyn Tray>,
    notifier: Box<dyn Notifier>,
    power: Box<dyn Power>,
    app: Box<dyn AppCloser>,
    i18n: I18n,
    status: Status,
    session: Option<Session>,
    coalesce: Coalescer,
    idle: Option<IdleGuard>,
    recent: Vec<RecentItem>,
    /// Foreign-lease notices that offer "Wait": the stream and the game's label.
    waitable: HashMap<NoticeId, (Stream, String)>,
    /// Whether "Open library" has an app to start, re-checked at most every 30 s.
    gui: crate::gui::PresenceCache,
}

impl Presence {
    fn new(
        tray: Box<dyn Tray>,
        notifier: Box<dyn Notifier>,
        power: Box<dyn Power>,
        app: Box<dyn AppCloser>,
        i18n: I18n,
        status: Status,
    ) -> Self {
        Self {
            tray,
            notifier,
            power,
            app,
            i18n,
            status,
            session: None,
            coalesce: Coalescer::default(),
            idle: None,
            recent: Vec::new(),
            waitable: HashMap::new(),
            gui: crate::gui::PresenceCache::default(),
        }
    }

    fn show(&self) {
        let session = self.session.as_ref().map(session_input);
        let mut input = status_input(&self.status);
        input.recent.clone_from(&self.recent);
        // The app may have been installed or removed since: re-checked once the cache ages.
        input.open_library = self
            .gui
            .get(std::time::Instant::now(), || crate::gui::locate().is_some());
        let view = tray_view(&input, session.as_ref(), &self.i18n);
        self.tray.show(&view);
    }

    fn on_event(&mut self, e: &Event, settings: NotificationSettings) {
        // The switch is checked first so a silenced notice doesn't use up the coalescing slot.
        if let Some((stream, kind, ev)) = notice_for(e, Some(&self.status))
            && allowed(&settings, &ev)
            && self.coalesce.allow(&stream, kind, now_ms())
        {
            let id = self.notifier.notify(notice(&ev, &self.i18n));
            if let (Event::LeaseWarning(l), NoticeEvent::ForeignLease { game, .. }) = (e, &ev) {
                self.waitable.insert(
                    id,
                    (
                        (l.player.clone(), l.emulator.clone(), l.game.clone()),
                        game.clone(),
                    ),
                );
            }
        }
        match e {
            Event::StatusChanged(s) => {
                self.status = s.clone();
                // Transfers keep the machine from idle-sleeping (never a user suspend).
                if s.state == StatusState::Syncing {
                    if self.idle.is_none() {
                        self.idle = Some(self.power.block_idle("Syncing saves"));
                    }
                } else {
                    self.idle = None;
                }
                self.show();
            }
            Event::SessionChanged(s) => {
                self.session.clone_from(s);
                self.show();
            }
            _ => {}
        }
    }
}

/// The menu item `id` names, if a click on it may launch the game.
fn playable<'a>(recent: &'a [RecentItem], id: &str) -> Option<&'a RecentItem> {
    recent.iter().find(|i| i.launchable && i.id == id)
}

/// Sends the request a tray click means. A failed "Play" comes back as a notice.
fn tray_click(
    a: &TrayAction,
    handle: &ServiceHandle,
    presence: Option<&Presence>,
    own_tx: &mpsc::Sender<(NoticeEvent, Option<Stream>)>,
) {
    if *a == TrayAction::OpenLibrary {
        open_library(presence);
        return;
    }
    if *a == TrayAction::CloseApp {
        if let Some(p) = presence {
            p.app.close_app();
        }
        return;
    }
    let Some(r) = tray_request(a, now_ms()) else {
        return;
    };
    let h = handle.clone();
    let (
        TrayAction::Play(id),
        Request::Play {
            player,
            emulator,
            game,
            ..
        },
    ) = (a, &r)
    else {
        tokio::spawn(async move { h.call(r).await });
        return;
    };
    // Only a launchable item of the current menu plays; a stale or disabled one does nothing.
    let Some(item) = presence.and_then(|p| playable(&p.recent, id)) else {
        return;
    };
    let label = item.label.clone();
    let stream = (player.clone(), emulator.clone(), game.clone());
    let out = own_tx.clone();
    let lang = presence.map_or_else(I18n::env_lang, |p| p.i18n.lang());
    tokio::spawn(async move {
        if let Response::Error(e) = h.call(r).await {
            tracing::info!("tray play did not launch ({})", e.code);
            let ev = play_failed(&label, &e, &I18n::new(lang));
            let _ = out.send((ev, Some(stream))).await;
        }
    });
}

/// "Open library": starts the desktop app on Games (D53). Found again at click time, since
/// the menu may be stale; a failed spawn becomes a notice.
fn open_library(presence: Option<&Presence>) {
    open_library_with(presence, crate::gui::locate, crate::gui::open_library);
}

/// [`open_library`] over its lookup and spawn, so the click path is tested without either.
/// It never sends an IPC request: the app is started, not asked.
fn open_library_with(
    presence: Option<&Presence>,
    locate: impl FnOnce() -> Option<std::path::PathBuf>,
    spawn: impl FnOnce(&std::path::Path) -> std::io::Result<()>,
) {
    let Some(p) = presence else {
        return;
    };
    let gui = locate();
    p.gui.set(std::time::Instant::now(), gui.is_some());
    let result = gui.map_or_else(
        || Err(std::io::Error::from(std::io::ErrorKind::NotFound)),
        |gui| spawn(&gui),
    );
    if let Err(e) = result {
        tracing::warn!("open library failed: {e}");
        let ev = NoticeEvent::OpenLibraryFailed {
            error: e.to_string(),
        };
        p.notifier.notify(notice(&ev, &p.i18n));
        p.show(); // the item may have to go
    }
}

/// Runs the daemon until `shutdown` resolves or a client sends `Shutdown` (no tray click ends
/// it, D80); then stops the service and drops the server (which unlinks the socket).
pub async fn run(
    handle: ServiceHandle,
    server: Server,
    desktop: Option<Desktop>,
    i18n: I18n,
    activity: ActivityLog,
    shutdown: impl Future<Output = ()>,
) {
    let activity = std::sync::Arc::new(activity);
    let (quit_tx, mut quit_rx) = mpsc::channel(1);
    let ipc = tokio::spawn(lemusync_host::serve(
        server,
        handle.clone(),
        std::sync::Arc::new(crate::activity::ActivityHooks::new(activity.clone())),
        quit_tx,
    ));
    let mut events = handle.subscribe();
    let lang = i18n.lang();
    let (mut tray_rx, mut notice_rx) = (None, None);
    let mut presence = desktop.map(|d| {
        tray_rx = Some(d.tray_actions);
        notice_rx = Some(d.notice_actions);
        Presence::new(d.tray, d.notifier, d.power, d.app, i18n, handle.status())
    });
    let mut sleep_rx = presence.as_ref().map(|p| p.power.sleep_events());
    // Notices from background tasks (tray "Play", "Wait"), with the stream "Wait" would poll.
    let (own_tx, mut own_rx) = mpsc::channel::<(NoticeEvent, Option<Stream>)>(16);
    let (recent_tx, mut recent_rx) = mpsc::channel(4);
    if let Some(p) = &presence {
        p.show();
        tokio::spawn(fetch_recent(handle.clone(), lang, recent_tx.clone()));
    }
    let mut last_sync = None;
    let mut activity_state = ActivityState::new(handle.status().last_sync_ms);
    let mut notify_settings = NotificationSettings::default();
    tokio::pin!(shutdown);
    loop {
        tokio::select! {
            () = &mut shutdown => break,
            _ = quit_rx.recv() => break,
            e = events.recv() => match e {
                Ok(e) => {
                    record_activity(&activity, &e, &mut activity_state);
                    if let Some(p) = &mut presence {
                        let settings =
                            settings_for(&handle, &e, &p.status, &mut notify_settings).await;
                        p.on_event(&e, settings);
                        // A session ended (launcher mode may have uploaded by now).
                        if matches!(e, Event::SessionChanged(None)) {
                            tokio::spawn(fetch_recent(handle.clone(), lang, recent_tx.clone()));
                        }
                        // A finished sync may have added games: refresh the "Play" items.
                        if let Event::StatusChanged(s) = &e
                            && s.last_sync_ms != last_sync
                        {
                            last_sync = s.last_sync_ms;
                            tokio::spawn(fetch_recent(handle.clone(), lang, recent_tx.clone()));
                        }
                    }
                }
                Err(broadcast::error::RecvError::Lagged(n)) => {
                    tracing::debug!("event bus lagged: {n} events missed (activity entries may be lost)");
                }
                Err(broadcast::error::RecvError::Closed) => break,
            },
            Some(a) = recv_opt(tray_rx.as_mut()) => {
                tray_click(&a, &handle, presence.as_ref(), &own_tx);
            }
            Some((id, action)) = recv_opt(notice_rx.as_mut()) => {
                let target = presence.as_mut().and_then(|p| p.waitable.remove(&id));
                match (action.as_str(), target) {
                    (crate::notices::ACTION_WAIT, Some((stream, game))) => {
                        tokio::spawn(wait_for_lease(handle.clone(), stream, game, own_tx.clone(), WAIT_POLL));
                    }
                    (other, _) => tracing::info!("notification {} action {other}: nothing to do", id.0),
                }
            }
            Some((ev, stream)) = own_rx.recv() => show_own(presence.as_mut(), &handle, &mut notify_settings, ev, stream).await,
            Some(recent) = recent_rx.recv() => {
                if let Some(p) = &mut presence {
                    p.recent = recent;
                    p.show();
                }
            }
            Some(edge) = recv_opt(sleep_rx.as_mut()) => match edge {
                SleepEdge::Suspending => {
                    if tokio::time::timeout(SUSPEND_BUDGET, handle.suspend()).await.is_err() {
                        tracing::warn!("suspend checkpoint ran over {SUSPEND_BUDGET:?}");
                    }
                    if let Some(p) = &presence {
                        p.power.ack_suspend();
                    }
                }
                SleepEdge::Resumed => handle.resumed().await,
            },
        }
    }
    tracing::info!("stopping");
    handle.stop().await;
    ipc.abort();
    let _ = ipc.await; // the server (and its socket file) is dropped by now
}

/// `rx.recv()`, or never when there is no receiver (headless).
async fn recv_opt<T>(rx: Option<&mut mpsc::Receiver<T>>) -> Option<T> {
    match rx {
        Some(rx) => rx.recv().await,
        None => std::future::pending().await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{FakeAppCloser, FakeNotifier, FakePower, FakeTray};
    use lemusync_api::{ConflictInfo, LeaseInfo, StatusFacts};
    use lemusync_engine::RECENT_MAX;

    #[test]
    fn every_status_state_maps_onto_the_view() {
        let table = [
            (StatusFacts::default(), ViewState::Synced),
            (
                StatusFacts {
                    scanning: true,
                    ..Default::default()
                },
                ViewState::Scanning,
            ),
            (
                StatusFacts {
                    syncing: true,
                    uploads: 2,
                    ..Default::default()
                },
                ViewState::Syncing,
            ),
            (
                StatusFacts {
                    paused: true,
                    ..Default::default()
                },
                ViewState::Paused,
            ),
            (
                StatusFacts {
                    offline: true,
                    queued: 3,
                    ..Default::default()
                },
                ViewState::Offline,
            ),
            (
                StatusFacts {
                    conflicts: 1,
                    ..Default::default()
                },
                ViewState::Attention,
            ),
            (
                StatusFacts {
                    error: Some(ApiErrorKind::Quota),
                    ..Default::default()
                },
                ViewState::Error(ErrorKind::Quota),
            ),
        ];
        for (facts, want) in table {
            let input = status_input(&Status::from_facts(&facts));
            assert_eq!(input.state, want);
            assert_eq!(input.uploads, facts.uploads);
            assert_eq!(input.queued, facts.queued);
        }
        let t = I18n::new("en");
        let s = Status::from_facts(&StatusFacts {
            syncing: true,
            uploads: 3,
            ..Default::default()
        });
        assert_eq!(
            tray_view(&status_input(&s), None, &t).status_line,
            "Uploading 3 changes"
        );
    }

    #[test]
    fn events_become_activity_entries() {
        use lemusync_api::ErrorBody;
        use lemusync_api::TransferPhase::{Checking, Uploading};
        let d = tempfile::tempdir().unwrap();
        let log = ActivityLog::new(d.path());
        let conflict = Event::ConflictDetected(ConflictInfo {
            player: "A".into(),
            emulator: "cemu".into(),
            game: "g".into(),
            name: Some("BotW".into()),
            heads: vec![],
        });
        let err = Event::Error(ErrorBody {
            code: "storage_auth".into(),
            message: "denied".into(),
            detail: None,
        });
        let synced = |ms| {
            Event::StatusChanged(Status::from_facts(&StatusFacts {
                last_sync_ms: Some(ms),
                ..Default::default()
            }))
        };
        let progress = |phase| {
            Event::TransferProgress(lemusync_api::TransferProgress {
                player: "A".into(),
                emulator: "cemu".into(),
                game: "g".into(),
                phase,
                files_done: 0,
                files_total: 1,
                bytes_done: 0,
                bytes_total: 1,
            })
        };
        let mut st = ActivityState::new(Some(10));
        for e in [
            &conflict,
            &err,
            &synced(10),         // startup value again: nothing
            &progress(Checking), // idle check
            &synced(20),         // idle run: nothing
            &progress(Checking),
            &progress(Uploading),
            &progress(Uploading),
            &synced(50), // run with a transfer: one entry
            &synced(50),
        ] {
            if let Some(a) = activity_for(e, &mut st, 10) {
                log.append(a);
            }
        }
        log.flush();
        let r = log.read(10, None, None);
        let kinds: Vec<_> = r.entries.iter().map(|x| x.kind).collect();
        assert_eq!(
            kinds,
            [
                ActivityKind::Sync,
                ActivityKind::Error,
                ActivityKind::Conflict
            ]
        );
        assert_eq!(r.entries[0].game.as_deref(), Some("g"));
        assert_eq!(r.entries[2].game.as_deref(), Some("BotW"));
        assert_eq!(r.entries[0].ts_ms, 50);
    }

    #[test]
    fn startup_with_persisted_sync_logs_nothing_and_record_activity_drives_state() {
        let d = tempfile::tempdir().unwrap();
        let log = ActivityLog::new(d.path());
        let at = |ms| {
            Event::StatusChanged(Status::from_facts(&StatusFacts {
                last_sync_ms: Some(ms),
                ..Default::default()
            }))
        };
        let mut st = ActivityState::new(Some(7));
        record_activity(&log, &at(7), &mut st);
        record_activity(&log, &at(8), &mut st);
        log.flush();
        assert_eq!(log.read(10, None, None).entries.len(), 0);
    }

    #[test]
    fn events_become_notices_only_when_they_need_the_player() {
        let conflict = Event::ConflictDetected(ConflictInfo {
            player: "A".into(),
            emulator: "cemu".into(),
            game: "g".into(),
            name: Some("BotW".into()),
            heads: vec![],
        });
        let (key, kind, ev) = notice_for(&conflict, None).unwrap();
        assert_eq!((key.as_str(), kind), ("A/cemu/g", "conflict"));
        assert_eq!(
            ev,
            NoticeEvent::Conflict {
                game: "BotW".into()
            }
        );
        let lease = |live| {
            Event::LeaseWarning(LeaseInfo {
                player: "A".into(),
                emulator: "cemu".into(),
                game: "g".into(),
                device_id: "d".into(),
                device: "Deck".into(),
                renewed_at_ms: 0,
                live,
                ours: false,
            })
        };
        assert!(notice_for(&lease(true), None).is_some());
        assert!(notice_for(&lease(false), None).is_none());
        let auth = Status::from_facts(&StatusFacts {
            error: Some(ApiErrorKind::Auth),
            ..Default::default()
        });
        let ev = Event::StatusChanged(auth.clone());
        assert!(notice_for(&ev, None).is_some());
        // Still the same error: no new notice.
        assert!(notice_for(&ev, Some(&auth)).is_none());
        let synced = Event::StatusChanged(Status::from_facts(&StatusFacts::default()));
        assert!(notice_for(&synced, None).is_none());
    }

    #[test]
    fn tray_clicks_become_requests() {
        assert_eq!(
            tray_request(&TrayAction::Pause1h, 1_000),
            Some(Request::Pause {
                until_ms: Some(1_000 + 3_600_000)
            })
        );
        assert_eq!(
            tray_request(&TrayAction::SyncNow, 0),
            Some(Request::Sync { dry_run: false })
        );
        assert_eq!(tray_request(&TrayAction::CloseApp, 0), None);
        assert_eq!(tray_request(&TrayAction::OpenLibrary, 0), None);
        let id = play_ref("Ana", "cemu", "101c9400");
        assert_eq!(
            tray_request(&TrayAction::Play(id), 0),
            Some(Request::Play {
                player: "Ana".into(),
                emulator: "cemu".into(),
                game: "101c9400".into(),
                args: vec![],
            })
        );
        assert_eq!(tray_request(&TrayAction::Play("junk".into()), 0), None);
    }

    #[test]
    fn not_set_up_is_its_own_error() {
        let s = Status::from_facts(&StatusFacts {
            error: Some(ApiErrorKind::NotSetUp),
            ..Default::default()
        });
        assert_eq!(
            status_input(&s).state,
            ViewState::Error(ErrorKind::NotSetUp)
        );
    }

    fn recent_fixture() -> (StatusReport, GamesReport) {
        use lemusync_api::{GameInfo, GameSource, StreamStatus};
        let stream = |p: &str, g: &str, ms: Option<u64>| StreamStatus {
            player: p.into(),
            emulator: "cemu".into(),
            game: g.into(),
            name: None,
            account: None,
            base: None,
            last_version_ms: ms,
        };
        let game = |k: &str, path: Option<&str>| GameInfo {
            emulator: "cemu".into(),
            key: k.into(),
            name: Some(format!("Game {k}")),
            path: path.map(Into::into),
            source: GameSource::Config,
            aliases: vec![],
            art: None,
            banner: None,
        };
        let st = StatusReport {
            api_version: 1,
            device: "pc".into(),
            device_id: "d".into(),
            repo: None,
            backend: None,
            grants: vec![],
            players: vec!["Ana".into()],
            streams: vec![
                stream("Ana", "AA", Some(10)),
                stream("Ana", "bb", None),
                stream("Ana", "cc", Some(30)),
                stream("Ana", "dd", Some(20)),
            ],
            daemon: None,
        };
        let games = GamesReport {
            api_version: 1,
            games: vec![
                game("aa", Some("/g/a")),
                game("bb", Some("/g/b")),
                game("cc", Some("/g/c")),
            ],
        };
        (st, games)
    }

    #[test]
    fn play_items_are_newest_first_and_unlaunchable_ones_are_disabled() {
        let t = I18n::new("en");
        let (mut st, games) = recent_fixture();
        let r = recent_games(&st, &games, &t);
        let labels: Vec<&str> = r.iter().map(|i| i.label.as_str()).collect();
        // Newest first, never-synced last; "dd" is not in the catalog: its key, disabled.
        assert_eq!(
            labels,
            ["Game cc", "dd (no game file)", "Game aa", "Game bb"]
        );
        let launchable: Vec<bool> = r.iter().map(|i| i.launchable).collect();
        assert_eq!(launchable, [true, false, true, true]);
        assert_eq!(r[0].id, play_ref("Ana", "cemu", "cc"));
        // The stream's own name beats the key; the player shows when there are several.
        st.streams[3].name = Some("Bayonetta 2".into());
        st.players.push("Bea".into());
        assert_eq!(
            recent_games(&st, &games, &I18n::new("es"))[1].label,
            "Bayonetta 2 · Ana (sin archivo del juego)"
        );
    }

    #[test]
    fn a_game_with_several_saves_is_one_item_that_plays_the_game_d59() {
        let (mut st, mut games) = recent_fixture();
        let dolphin = |g: &str, ms: u64| lemusync_api::StreamStatus {
            emulator: "dolphin".into(),
            game: g.into(),
            last_version_ms: Some(ms),
            ..st.streams[0].clone()
        };
        st.streams = vec![
            dolphin("01-gz2e-gczelda", 40),
            dolphin("01-gz2e-gczelda2", 50),
        ];
        games.games = vec![lemusync_api::GameInfo {
            emulator: "dolphin".into(),
            key: "01-gz2e".into(),
            name: Some("Twilight Princess".into()),
            path: Some("/roms/tp.rvz".into()),
            source: lemusync_api::GameSource::Config,
            aliases: vec![],
            art: None,
            banner: None,
        }];
        let r = recent_games(&st, &games, &I18n::new("en"));
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].id, play_ref("Ana", "dolphin", "01-gz2e"));
        assert_eq!(r[0].label, "Twilight Princess");
    }

    #[test]
    fn two_players_give_one_item_per_stream_newest_first() {
        let (mut st, games) = recent_fixture();
        st.players.push("Bea".into());
        st.streams = vec![
            lemusync_api::StreamStatus {
                game: "aa".into(),
                last_version_ms: Some(100),
                player: "Bea".into(),
                ..st.streams[0].clone()
            },
            lemusync_api::StreamStatus {
                game: "aa".into(),
                last_version_ms: Some(200),
                ..st.streams[0].clone()
            },
        ];
        let r = recent_games(&st, &games, &I18n::new("en"));
        let got: Vec<(String, &str)> = r.iter().map(|i| (i.id.clone(), i.label.as_str())).collect();
        assert_eq!(
            got,
            [
                (play_ref("Ana", "cemu", "aa"), "Game aa · Ana"),
                (play_ref("Bea", "cemu", "aa"), "Game aa · Bea"),
            ]
        );
        st.players.pop();
        st.streams.pop();
        assert_eq!(
            recent_games(&st, &games, &I18n::new("en"))[0].label,
            "Game aa"
        );
    }

    #[test]
    fn equal_times_order_by_name_then_player() {
        let (mut st, games) = recent_fixture();
        st.players.push("Bea".into());
        let base = st.streams[0].clone();
        let mk = |p: &str, g: &str, ms| lemusync_api::StreamStatus {
            player: p.into(),
            game: g.into(),
            last_version_ms: ms,
            ..base.clone()
        };
        for ms in [Some(5), None] {
            st.streams = vec![
                mk("Bea", "bb", ms),
                mk("Ana", "bb", ms),
                mk("Ana", "aa", ms),
            ];
            let labels: Vec<String> = recent_games(&st, &games, &I18n::new("en"))
                .into_iter()
                .map(|i| i.label)
                .collect();
            assert_eq!(labels, ["Game aa · Ana", "Game bb · Ana", "Game bb · Bea"]);
        }
    }

    #[test]
    fn play_items_stop_at_the_cap() {
        let (mut st, games) = recent_fixture();
        let first = st.streams[0].clone();
        st.streams = (0..20u64)
            .map(|n| lemusync_api::StreamStatus {
                game: format!("g{n}"),
                last_version_ms: Some(n),
                ..first.clone()
            })
            .collect();
        let r = recent_games(&st, &games, &I18n::new("en"));
        assert_eq!(r.len(), RECENT_MAX);
        assert_eq!(r[0].id, play_ref("Ana", "cemu", "g19"));
    }

    #[test]
    fn only_a_launchable_menu_item_plays() {
        let item = |id: &str, launchable| RecentItem {
            id: id.into(),
            label: id.into(),
            launchable,
        };
        let menu = vec![item("a", true), item("b", false)];
        assert!(playable(&menu, "a").is_some());
        assert!(playable(&menu, "b").is_none());
        assert!(playable(&menu, "gone").is_none());
    }

    #[test]
    fn a_failed_tray_play_says_why() {
        let t = I18n::new("en");
        let body = |code: &str, detail: &str| ErrorBody {
            code: code.into(),
            message: "m".into(),
            detail: Some(detail.into()),
        };
        assert_eq!(
            play_failed("BotW", &body("lease_held", "Deck"), &t),
            NoticeEvent::ForeignLease {
                game: "BotW".into(),
                device: "Deck".into()
            }
        );
        assert_eq!(
            play_failed("BotW", &body("needs_decision", "g"), &t),
            NoticeEvent::Conflict {
                game: "BotW".into()
            }
        );
        let NoticeEvent::PlayFailed { reason, .. } =
            play_failed("BotW", &body("emulator_running", "Cemu"), &t)
        else {
            panic!("play failed")
        };
        assert!(reason.contains("Cemu"), "{reason}");
    }

    fn presence_with(tray: &FakeTray, notifier: &FakeNotifier) -> Presence {
        Presence::new(
            Box::new(tray.clone()),
            Box::new(notifier.clone()),
            Box::new(FakePower::default()),
            Box::new(FakeAppCloser::default()),
            I18n::new("en"),
            Status::from_facts(&StatusFacts::default()),
        )
    }

    #[tokio::test]
    async fn a_settings_read_that_stalls_falls_back_to_the_last_known() {
        // The service queues requests during a sync; the loop must not wait for it (B3).
        let mut last = NotificationSettings {
            conflict_detected: false,
            ..NotificationSettings::default()
        };
        let got = settings_or_last(std::future::pending(), &mut last).await;
        assert!(
            !got.conflict_detected,
            "the last known settings, not the defaults"
        );
        // A good answer replaces the last known.
        let fresh = serde_json::to_value(NotificationSettings::default()).unwrap();
        let got = settings_or_last(async { Response::ConfigValue(fresh) }, &mut last).await;
        assert!(got.conflict_detected && last.conflict_detected);
        // A bad answer keeps it.
        last.lease_warning = false;
        let got = settings_or_last(async { Response::Paused }, &mut last).await;
        assert!(!got.lease_warning);
    }
    #[test]
    fn a_conflict_notice_follows_notifications_conflict_detected() {
        let conflict = Event::ConflictDetected(ConflictInfo {
            player: "A".into(),
            emulator: "cemu".into(),
            game: "g".into(),
            name: Some("BotW".into()),
            heads: vec![],
        });
        let sent = |s: NotificationSettings| {
            let (tray, notifier) = (FakeTray::default(), FakeNotifier::default());
            presence_with(&tray, &notifier).on_event(&conflict, s);
            let sent = notifier.sent.lock().unwrap();
            sent.len()
        };
        assert_eq!(sent(NotificationSettings::default()), 1);
        let off = NotificationSettings {
            conflict_detected: false,
            ..Default::default()
        };
        assert_eq!(sent(off), 0);
        assert_eq!(
            sent(NotificationSettings {
                enabled: false,
                ..Default::default()
            }),
            0
        );
    }

    #[test]
    fn open_library_failures_become_a_notice_and_drop_the_item() {
        // Not found: a notice, and the menu is rebuilt without the item.
        let (tray, notifier) = (FakeTray::default(), FakeNotifier::default());
        let p = presence_with(&tray, &notifier);
        open_library_with(Some(&p), || None, |_| panic!("spawned"));
        assert_eq!(notifier.sent.lock().unwrap().len(), 1);
        let shown = tray.shown.lock().unwrap();
        assert_eq!(shown.len(), 1);
        assert!(!shown[0].open_library);
        drop(shown);

        // Found but the spawn fails: a notice with the OS's error.
        let (tray, notifier) = (FakeTray::default(), FakeNotifier::default());
        let p = presence_with(&tray, &notifier);
        open_library_with(
            Some(&p),
            || Some("/x/lemusync-gui".into()),
            |_| Err(std::io::ErrorKind::PermissionDenied.into()),
        );
        let sent = notifier.sent.lock().unwrap();
        assert_eq!(sent.len(), 1);
        assert!(
            sent[0].body.contains("ermission denied"),
            "{}",
            sent[0].body
        );

        // A spawn that works says nothing and leaves the menu alone.
        let (tray, notifier) = (FakeTray::default(), FakeNotifier::default());
        let p = presence_with(&tray, &notifier);
        open_library_with(Some(&p), || Some("/x/lemusync-gui".into()), |_| Ok(()));
        assert!(notifier.sent.lock().unwrap().is_empty());
        assert!(tray.shown.lock().unwrap().is_empty());
        // The click is no IPC request.
        assert_eq!(tray_request(&TrayAction::OpenLibrary, 0), None);
    }

    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread")]
    async fn the_trays_close_app_closes_the_app_and_the_daemon_keeps_serving() {
        use std::sync::atomic::Ordering;

        let root = tempfile::tempdir().unwrap();
        let mut env = lemusync_engine::EngineEnv::system().unwrap();
        env.locations = lemusync_engine::Locations::under(root.path());
        env.secrets = std::sync::Arc::new(lemusync_engine::DisabledSecrets);
        let engine = lemusync_engine::Engine::open(env).unwrap();
        let socket = root.path().join("run").join("daemon.sock");
        let server = Server::bind(&socket).unwrap();
        let (service, handle) =
            lemusync_engine::Service::new(engine, lemusync_engine::ServiceConfig::default());
        let thread = service.spawn().unwrap();

        let (clicks, tray_actions) = mpsc::channel(4);
        let closer = FakeAppCloser::default();
        let desktop = Desktop {
            tray: Box::new(FakeTray::default()),
            tray_actions,
            notifier: Box::new(FakeNotifier::default()),
            notice_actions: mpsc::channel(1).1,
            power: Box::new(FakePower::default()),
            app: Box::new(closer.clone()),
        };
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        let daemon = run(
            handle,
            server,
            Some(desktop),
            I18n::new("en"),
            ActivityLog::new(root.path()),
            async {
                let _ = stopped.await;
            },
        );
        tokio::pin!(daemon);
        let client = async {
            clicks.send(TrayAction::CloseApp).await.unwrap();
            while closer.calls.load(Ordering::SeqCst) == 0 {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
            let mut c = lemusync_ipc::Client::connect(&socket, "test")
                .await
                .unwrap();
            c.call(Request::Status).await.unwrap()
        };
        let answer = tokio::select! {
            () = &mut daemon => panic!("the tray click stopped the daemon"),
            r = tokio::time::timeout(Duration::from_secs(20), client) => r.unwrap(),
        };
        assert!(matches!(answer, Response::Status(_)), "{answer:?}");
        assert_eq!(closer.calls.load(Ordering::SeqCst), 1);
        stop.send(()).unwrap();
        daemon.await;
        drop(thread.join());
    }
}
