//! Human (Fluent) or `--json` output. JSON goes to stdout; human results to stdout, problems to stderr.

use fluent_bundle::FluentValue;
use std::io::IsTerminal;
use std::time::Duration;

use lemusync_api::{
    API_VERSION, ConflictInfo, DoctorReport, ErrorBody, ErrorReport, HistoryReport, LeaseInfo,
    PlayReport, ScanReport, StatusReport, StreamAction, StreamReport, SyncReport, Warning,
    WarningCode,
};
use lemusync_engine::EngineError;
use serde::Serialize;

use crate::games_cmd::label;
use crate::i18n::{I18n, s};

pub fn json<T: Serialize>(value: &T) {
    match serde_json::to_string(value) {
        Ok(text) => println!("{text}"),
        Err(e) => eprintln!("{e}"),
    }
}

fn snake<T: Serialize>(value: &T) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// The data part of an error, never translated (paths, ids, provider text).
/// Storage text goes on its own `Details` line (`store_detail`), never in the message.
fn detail(e: &EngineError) -> String {
    e.payload()
}

pub fn error(t: &I18n, as_json: bool, e: &EngineError) {
    if as_json {
        json(&error_report(e));
    } else {
        let (text, detail) = error_lines(t, e);
        eprintln!("{text}");
        if let Some(d) = detail {
            let dim = color_allowed(
                std::env::var_os("NO_COLOR"),
                std::io::stderr().is_terminal(),
            );
            if dim {
                eprintln!("\x1b[2m{d}\x1b[0m");
            } else {
                eprintln!("{d}");
            }
        }
    }
}

/// The provider's raw text behind a storage error: redacted (B2), control characters
/// stripped, capped. `None` for other errors.
fn store_detail(e: &EngineError) -> Option<String> {
    let EngineError::Store(s) = e else {
        return None;
    };
    Some(clean(s.message()))
}

/// Provider text made safe to print: redacted (B2), control characters replaced, capped.
fn clean(text: &str) -> String {
    lemusync_engine::redact(text)
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(DETAIL_MAX)
        .collect()
}

/// Characters of provider text shown at most.
const DETAIL_MAX: usize = 500;

/// `--json` errors: storage errors get the English message and a `detail` field.
fn error_report(e: &EngineError) -> ErrorReport {
    let detail = store_detail(e);
    let message = if detail.is_some() {
        error_text(&I18n::new("en"), e)
    } else {
        e.to_string()
    };
    ErrorReport {
        api_version: API_VERSION,
        error: ErrorBody {
            code: e.code().to_owned(),
            message,
            detail,
        },
    }
}

/// The human message, and for storage errors a second `Details: …` line.
fn error_lines(t: &I18n, e: &EngineError) -> (String, Option<String>) {
    let detail = store_detail(e).map(|d| t.t("error-details", &[("detail", s(d))]));
    (error_text(t, e), detail)
}

/// Engine payloads are keys (`key` or `key:data`, Task 11/13): each key has its own message
/// `error-<code>-<key>`. Anything else is data and goes through the generic `error-<code>`.
fn error_text(t: &I18n, e: &EngineError) -> String {
    coded_text(t, e.code(), &detail(e))
}

fn coded_text(t: &I18n, code: &str, detail: &str) -> String {
    let (key, data) = detail.split_once(':').unwrap_or((detail, ""));
    t.get(
        &format!("error-{code}-{key}"),
        &[("detail", s(data.to_owned()))],
    )
    .unwrap_or_else(|| {
        t.t(
            &format!("error-{code}"),
            &[("detail", s(detail.to_owned()))],
        )
    })
}

pub fn line(t: &I18n, key: &str, args: &[(&str, FluentValue<'static>)]) {
    println!("{}", t.t(key, args));
}

pub fn warnings(t: &I18n, warnings: &[Warning]) {
    for w in warnings {
        eprintln!(
            "{}",
            t.t(
                &format!("warning-{}", snake(&w.code)),
                &[("detail", s(w.detail.clone()))]
            )
        );
    }
}

/// ANSI colors on stdout: only for a terminal, and never with `NO_COLOR` set (no-color.org).
pub fn color_on() -> bool {
    use std::io::IsTerminal;
    color_allowed(
        std::env::var_os("NO_COLOR"),
        std::io::stdout().is_terminal(),
    )
}

fn color_allowed(no_color: Option<std::ffi::OsString>, tty: bool) -> bool {
    tty && no_color.is_none_or(|v| v.is_empty())
}

/// Green when the stream is settled, yellow when it waits on the user, red for a conflict.
fn paint(action: StreamAction, text: String, color: bool) -> String {
    let code = match action {
        StreamAction::Nothing
        | StreamAction::Adopt
        | StreamAction::FastForward
        | StreamAction::Upload
        | StreamAction::Resolved => "32",
        StreamAction::Skipped | StreamAction::NeedsAccount | StreamAction::LocalMissing => "33",
        StreamAction::UploadThenConflict | StreamAction::Conflict | StreamAction::RemoteBehind => {
            "31"
        }
    };
    if color {
        format!("\x1b[{code}m{text}\x1b[0m")
    } else {
        text
    }
}

fn pad(text: &str, width: usize) -> String {
    format!(
        "{text}{}",
        " ".repeat(width.saturating_sub(text.chars().count()))
    )
}

/// One aligned line per stream, then warnings. `elapsed` is shown when given.
pub fn sync(t: &I18n, r: &SyncReport, color: bool, elapsed: Option<Duration>) {
    let pw = r
        .streams
        .iter()
        .map(|st| st.player.chars().count())
        .max()
        .unwrap_or(0);
    let gw = r
        .streams
        .iter()
        .map(|st| st.game.chars().count())
        .max()
        .unwrap_or(0);
    for st in &r.streams {
        let action = paint(
            st.action,
            t.t(&format!("action-{}", snake(&st.action)), &[]),
            color,
        );
        let mut args = vec![
            ("player", s(pad(&st.player, pw))),
            ("game", s(pad(&st.game, gw))),
            ("action", s(action)),
        ];
        let key = if st.files > 0 {
            args.push(("files", FluentValue::from(st.files)));
            args.push(("size", s(crate::progress::mb(st.bytes))));
            "sync-line-moved"
        } else {
            "sync-line"
        };
        line(t, key, &args);
    }
    warnings(t, &r.warnings);
    if r.dry_run {
        line(t, "dry-run", &[]);
    }
    if let Some(e) = elapsed {
        line(
            t,
            "sync-elapsed",
            &[("secs", s(format!("{:.1}", e.as_secs_f64())))],
        );
    }
}

/// After `play`: how the emulator exited, then the upload's stream line (one per save stream
/// when the game has several, D59) and warnings. `game` is the game as [`label`] shows it.
pub fn play(t: &I18n, emulator: &str, r: &PlayReport, game: &str, color: bool) {
    for l in play_lines(t, emulator, r, game, color) {
        println!("{l}");
    }
    warnings(t, &r.warnings);
}

/// The stdout lines of [`play`]. A stream whose upload failed (an `upload_failed` warning)
/// reads as kept on this device; a game with no save as nothing to sync.
fn play_lines(t: &I18n, emulator: &str, r: &PlayReport, game: &str, color: bool) -> Vec<String> {
    let mut out = vec![t.t(
        "play-done",
        &[
            ("emulator", s(emulator.to_owned())),
            ("code", FluentValue::from(r.exit_code)),
        ],
    )];
    let failed: Vec<&str> = r
        .warnings
        .iter()
        .filter(|w| w.code == WarningCode::UploadFailed)
        .filter_map(|w| w.detail.split_once(": ").map(|(g, _)| g))
        .collect();
    let nothing = r.uploaded_streams.is_empty()
        && r.uploaded.action == StreamAction::Nothing
        && r.uploaded.files == 0
        && r.uploaded.version.is_none();
    if r.uploaded_streams.len() > 1 {
        for st in &r.uploaded_streams {
            let label = format!("{game} ({})", st.game);
            out.push(upload_line(
                t,
                st,
                &label,
                failed.contains(&st.game.as_str()),
                color,
            ));
        }
    } else if let [st] = r.uploaded_streams.as_slice() {
        out.push(upload_line(
            t,
            st,
            game,
            failed.contains(&st.game.as_str()),
            color,
        ));
    } else if nothing {
        out.push(t.t("play-nothing", &[("game", s(game.to_owned()))]));
    } else {
        out.push(upload_line(t, &r.uploaded, game, false, color));
    }
    out
}

fn upload_line(t: &I18n, st: &StreamReport, game: &str, failed: bool, color: bool) -> String {
    let player = ("player", s(st.player.clone()));
    let game = ("game", s(game.to_owned()));
    if failed {
        let kept = t.t("play-kept-local", &[]);
        let kept = if color {
            format!("\x1b[33m{kept}\x1b[0m")
        } else {
            kept
        };
        return t.t("sync-line", &[player, game, ("action", s(kept))]);
    }
    let action = paint(
        st.action,
        t.t(&format!("action-{}", snake(&st.action)), &[]),
        color,
    );
    let mut args = vec![player, game, ("action", s(action))];
    let key = if st.files > 0 {
        args.push(("files", FluentValue::from(st.files)));
        args.push(("size", s(crate::progress::mb(st.bytes))));
        "sync-line-moved"
    } else {
        "sync-line"
    };
    t.t(key, &args)
}

/// Every conflict with its heads, numbered as `play` asks.
pub fn conflicts(t: &I18n, list: &[ConflictInfo]) {
    if list.is_empty() {
        line(t, "conflicts-none", &[]);
    }
    for c in list {
        line(
            t,
            "conflict-stream",
            &[
                ("player", s(c.player.clone())),
                ("emulator", s(c.emulator.clone())),
                ("game", s(label(c.name.as_deref(), &c.game))),
            ],
        );
        for (i, h) in c.heads.iter().enumerate() {
            println!(
                "  {}",
                t.t(
                    "conflict-head",
                    &[
                        ("n", FluentValue::from(i + 1)),
                        ("version", s(h.version.clone())),
                        ("device", s(h.device_name.clone())),
                        ("files", FluentValue::from(h.files)),
                    ],
                )
            );
        }
    }
}

pub fn leases(t: &I18n, list: &[LeaseInfo], now_ms: i64) {
    if list.is_empty() {
        line(t, "lease-none", &[]);
    }
    for l in list {
        let ago = now_ms.saturating_sub(l.renewed_at_ms).max(0) / 1000;
        line(
            t,
            if l.live {
                "lease-line"
            } else {
                "lease-line-stale"
            },
            &[
                ("player", s(l.player.clone())),
                ("emulator", s(l.emulator.clone())),
                ("game", s(l.game.clone())),
                ("device", s(l.device.clone())),
                ("ago", FluentValue::from(ago)),
                ("ours", s(if l.ours { "yes" } else { "no" })),
            ],
        );
    }
}

pub fn scan(t: &I18n, r: &ScanReport) {
    for i in &r.installs {
        line(
            t,
            "scan-install",
            &[
                ("emulator", s(i.emulator.clone())),
                ("base", s(i.base.clone())),
            ],
        );
        for p in &i.needs_grant {
            line(t, "scan-needs-grant", &[("path", s(p.clone()))]);
        }
        let unknown = t.t("scan-unknown", &[]);
        for a in &i.accounts {
            line(
                t,
                "scan-account",
                &[
                    ("id", s(a.id.clone())),
                    ("name", s(a.name.clone().unwrap_or_else(|| unknown.clone()))),
                    (
                        "player",
                        s(a.player.clone().unwrap_or_else(|| unknown.clone())),
                    ),
                ],
            );
        }
        for sv in &i.saves {
            let key = if sv.orphaned {
                "scan-orphan"
            } else {
                "scan-save"
            };
            line(
                t,
                key,
                &[
                    ("game", s(sv.game.clone())),
                    ("account", s(sv.account.clone())),
                    ("files", FluentValue::from(sv.files)),
                ],
            );
        }
    }
    warnings(t, &r.warnings);
}

pub fn status(t: &I18n, r: &StatusReport) {
    line(
        t,
        "status-device",
        &[("device", s(format!("{} ({})", r.device, r.device_id)))],
    );
    match (&r.repo, &r.backend) {
        (Some(repo), backend) => line(
            t,
            "status-repo",
            &[
                ("repo", s(repo.clone())),
                ("backend", s(backend.clone().unwrap_or_default())),
            ],
        ),
        (None, _) => line(t, "status-no-repo", &[]),
    }
    for g in &r.grants {
        line(t, "grant-done", &[("path", s(g.clone()))]);
    }
    let none = t.t("scan-unknown", &[]);
    for st in &r.streams {
        line(
            t,
            "status-stream",
            &[
                ("player", s(st.player.clone())),
                ("emulator", s(st.emulator.clone())),
                ("game", s(label(st.name.as_deref(), &st.game))),
                (
                    "account",
                    s(st.account.clone().unwrap_or_else(|| none.clone())),
                ),
            ],
        );
    }
    if let Some(d) = &r.daemon {
        line(
            t,
            "status-daemon",
            &[("state", s(daemon_state(t, &d.status)))],
        );
        if let Some(sn) = &d.session {
            line(
                t,
                "status-playing",
                &[
                    ("game", s(label(sn.name.as_deref(), &sn.game))),
                    ("player", s(sn.player.clone())),
                ],
            );
        }
    }
}

/// The daemon's state in the tray's words (status-and-notifications §Status model).
pub fn daemon_state(t: &I18n, st: &lemusync_api::Status) -> String {
    use lemusync_api::{ErrorKind, StatusState};
    let n = FluentValue::from;
    match st.state {
        StatusState::Synced => t.t("status-synced", &[]),
        StatusState::Scanning => t.t("status-scanning", &[]),
        StatusState::Syncing => match (st.uploads, st.downloads) {
            (up, 0) => t.t("status-uploading", &[("count", n(up))]),
            (0, down) => t.t("status-downloading", &[("count", n(down))]),
            (up, down) => t.t("status-syncing", &[("count", n(up.saturating_add(down)))]),
        },
        StatusState::Paused => t.t("status-paused", &[]),
        StatusState::Offline => t.t("status-offline", &[("count", n(st.queued))]),
        StatusState::Attention if st.conflicts > 0 => {
            t.t("status-conflicts", &[("count", n(st.conflicts))])
        }
        StatusState::Attention => t.t("status-foreign-leases", &[("count", n(st.foreign_leases))]),
        StatusState::Error => t.t(
            match st.error {
                Some(ErrorKind::Auth) => "status-error-auth",
                Some(ErrorKind::Quota) => "status-error-quota",
                Some(ErrorKind::Permission) => "status-error-permission",
                Some(ErrorKind::NotSetUp) => "status-error-not-set-up",
                Some(ErrorKind::Config) | None => "status-error-config",
            },
            &[],
        ),
    }
}

/// `key` is the game key the user asked for.
pub fn history(t: &I18n, r: &HistoryReport, key: &str) {
    line(
        t,
        "history-game",
        &[("game", s(label(r.name.as_deref(), key)))],
    );
    let head = t.t("history-head", &[]);
    for v in &r.versions {
        let marker = if v.head { head.clone() } else { String::new() };
        line(
            t,
            "history-version",
            &[
                ("id", s(v.id.clone())),
                ("files", FluentValue::from(v.files)),
                ("head", s(marker)),
            ],
        );
    }
    for b in &r.backups {
        line(t, "history-backup", &[("name", s(b.clone()))]);
    }
}

pub fn doctor(t: &I18n, r: &DoctorReport) {
    let dim = color_on();
    for (text, details) in doctor_lines(t, r) {
        println!("{text}");
        if let Some(d) = details {
            if dim {
                println!("\x1b[2m{d}\x1b[0m");
            } else {
                println!("{d}");
            }
        }
    }
}

/// One line per check; a failed storage check adds the dim `Details: …` line. Failed checks
/// show the same localized message as the CLI error with that code (Task 14).
fn doctor_lines(t: &I18n, r: &DoctorReport) -> Vec<(String, Option<String>)> {
    r.checks
        .iter()
        .map(|c| {
            let (status, message, details) = match c.code.as_deref() {
                None => {
                    let status = if c.ok { "doctor-ok" } else { "doctor-fail" };
                    (status, c.detail.clone(), None)
                }
                Some("skipped") => ("doctor-skip", t.t("doctor-skipped-backend", &[]), None),
                Some(code) if code.starts_with("backend") => {
                    let details = (!c.detail.is_empty())
                        .then(|| t.t("error-details", &[("detail", s(clean(&c.detail)))]));
                    ("doctor-fail", t.t(&format!("error-{code}"), &[]), details)
                }
                Some(code) => ("doctor-fail", coded_text(t, code, &c.detail), None),
            };
            let text = t.t(
                "doctor-check",
                &[
                    ("status", s(t.t(status, &[]))),
                    ("name", s(c.name.clone())),
                    ("detail", s(message)),
                ],
            );
            (text, details)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_needs_a_terminal_and_no_no_color() {
        assert!(color_allowed(None, true));
        assert!(color_allowed(Some("".into()), true));
        assert!(!color_allowed(Some("1".into()), true));
        assert!(!color_allowed(None, false));
    }

    #[test]
    fn actions_are_painted_only_when_asked() {
        assert_eq!(paint(StreamAction::Upload, "up".into(), false), "up");
        assert_eq!(
            paint(StreamAction::Upload, "up".into(), true),
            "\x1b[32mup\x1b[0m"
        );
        assert!(paint(StreamAction::Conflict, "c".into(), true).starts_with("\x1b[31m"));
        assert!(paint(StreamAction::Skipped, "s".into(), true).starts_with("\x1b[33m"));
    }

    fn play_report(uploaded: Vec<StreamReport>, warnings: Vec<Warning>) -> PlayReport {
        let stream = |game: &str, action, files| StreamReport {
            player: "Ana".into(),
            emulator: "dolphin".into(),
            game: game.into(),
            account: Some("main".into()),
            action,
            version: None,
            heads: vec![],
            done: true,
            files,
            bytes: 0,
        };
        PlayReport {
            api_version: API_VERSION,
            pulled: stream("01-gale", StreamAction::Nothing, 0),
            exit_code: 0,
            uploaded: stream("01-gale", StreamAction::Nothing, 0),
            pulled_streams: vec![],
            uploaded_streams: uploaded,
            lease: lemusync_api::PlayLease::Held,
            renewals: 0,
            warnings,
        }
    }

    #[test]
    fn a_play_with_no_save_reads_as_nothing_to_sync() {
        let r = play_report(vec![], vec![]);
        for (lang, want) in [("en", "nothing to sync"), ("es", "nada que sincronizar")] {
            let lines = play_lines(&I18n::new(lang), "dolphin", &r, "Melee", false);
            assert_eq!(lines.len(), 2, "{lines:?}");
            assert!(
                lines[1].contains("Melee") && lines[1].contains(want),
                "{lines:?}"
            );
        }
    }

    #[test]
    fn a_play_names_the_saves_uploaded_and_the_ones_kept_local() {
        let mut ok = play_report(vec![], vec![]).uploaded;
        ok.game = "01-gz2e-gczelda2".into();
        ok.action = StreamAction::Upload;
        ok.files = 1;
        let mut bad = ok.clone();
        bad.game = "01-gz2e-gczelda".into();
        bad.action = StreamAction::Nothing;
        bad.files = 0;
        bad.done = false;
        let r = play_report(
            vec![bad, ok],
            vec![Warning {
                code: WarningCode::UploadFailed,
                detail: "01-gz2e-gczelda: backend_offline".into(),
            }],
        );
        for (lang, up, kept) in [
            ("en", "uploaded", "stays on this device"),
            ("es", "subida", "queda en este dispositivo"),
        ] {
            let lines = play_lines(&I18n::new(lang), "dolphin", &r, "TP", false);
            assert_eq!(lines.len(), 3, "{lines:?}");
            assert!(
                lines[1].contains("TP (01-gz2e-gczelda)") && lines[1].contains(kept),
                "{lines:?}"
            );
            assert!(
                lines[2].contains("TP (01-gz2e-gczelda2)")
                    && lines[2].contains(up)
                    && !lines[2].contains(kept),
                "{lines:?}"
            );
        }
    }

    #[test]
    fn pad_counts_characters_not_bytes() {
        assert_eq!(pad("Ana", 5), "Ana  ");
        assert_eq!(pad("Íñigo", 5), "Íñigo");
    }

    fn store_error(class: lemusync_store::ErrorClass) -> EngineError {
        EngineError::Store(lemusync_store::StoreError::new(
            class,
            "Unexpected (temporary) at read, context: { url: https://acct.r2.example/bucket/x?X-Amz-Signature=FAKESIG123&token=FAKE-TOKEN\u{1b}[31m }",
        ))
    }

    #[test]
    fn storage_errors_are_friendly_with_a_redacted_detail_line() {
        use lemusync_store::ErrorClass;
        for lang in ["en", "es"] {
            let t = I18n::new(lang);
            for class in [
                ErrorClass::Transient,
                ErrorClass::Quota,
                ErrorClass::Auth,
                ErrorClass::Permanent,
            ] {
                let (text, detail) = error_lines(&t, &store_error(class));
                assert!(
                    !text.contains("Unexpected") && !text.contains("http"),
                    "{text}"
                );
                let detail = detail.unwrap();
                let prefix = if lang == "en" {
                    "Details: "
                } else {
                    "Detalles: "
                };
                assert!(detail.starts_with(prefix), "{detail}");
                assert!(detail.contains("Unexpected"), "{detail}");
                assert!(
                    !detail.contains("FAKESIG123") && !detail.contains("FAKE-TOKEN"),
                    "{detail}"
                );
                assert!(!detail.contains('\u{1b}'), "control characters stripped");
            }
            let offline = error_lines(&t, &store_error(ErrorClass::Transient)).0;
            let safe = if lang == "en" { "safe" } else { "seguras" };
            assert!(offline.contains(safe), "{offline}");
        }
        let other = error_lines(&I18n::new("en"), &EngineError::Io("disk full".into()));
        assert_eq!(other.1, None);
    }

    #[test]
    fn storage_errors_in_json_carry_code_message_and_detail() {
        use lemusync_store::ErrorClass;
        let v = serde_json::to_value(error_report(&store_error(ErrorClass::Transient))).unwrap();
        assert_eq!(v["error"]["code"], "backend_offline");
        let message = v["error"]["message"].as_str().unwrap();
        assert!(message.starts_with("Can't reach your storage"), "{message}");
        let detail = v["error"]["detail"].as_str().unwrap();
        assert!(
            detail.contains("REDACTED") && !detail.contains("FAKESIG123"),
            "{detail}"
        );
        let v = serde_json::to_value(error_report(&EngineError::Unlock)).unwrap();
        assert!(v["error"].get("detail").is_none());
    }

    #[test]
    fn engine_keys_get_their_own_message_and_data_stays_data() {
        for lang in ["en", "es"] {
            let t = I18n::new(lang);
            let short = error_text(&t, &EngineError::Usage("passphrase_too_short".into()));
            assert!(
                !short.contains("passphrase_too_short") && short.contains('8'),
                "{short}"
            );
            let big = error_text(&t, &EngineError::Usage("file_too_large:a/b.sav".into()));
            assert!(
                big.contains("a/b.sav") && !big.contains("file_too_large"),
                "{big}"
            );
            let repo = error_text(&t, &EngineError::NotSetUp("repo"));
            assert!(repo.contains("lemusync init"), "{repo}");
            let other = error_text(&t, &EngineError::Io("disk full".into()));
            assert!(other.contains("disk full"), "{other}");
            let game = error_text(
                &t,
                &EngineError::Usage("game_not_found:emulators.cemu.games.101c9500".into()),
            );
            assert!(
                game.contains("lemusync games")
                    && game.contains("lemusync config set emulators.cemu.games.101c9500"),
                "{game}"
            );
            for (code, want) in [
                ("game_no_save:dolphin/01-gz2e", "dolphin/01-gz2e"),
                (
                    "game_many_saves:01-gz2e-a, 01-gz2e-b",
                    "01-gz2e-a, 01-gz2e-b",
                ),
                ("flatpak_not_found:dolphin", "emulators.dolphin.exe"),
                ("flatpak_app_invalid:dolphin", "emulators.dolphin.exe"),
            ] {
                let text = error_text(&t, &EngineError::Usage(code.into()));
                let key = code.split(':').next().unwrap();
                assert!(text.contains(want) && !text.contains(key), "{text}");
            }
        }
    }

    fn report(class: lemusync_store::ErrorClass) -> DoctorReport {
        let e = store_error(class);
        let EngineError::Store(st) = &e else {
            unreachable!()
        };
        DoctorReport {
            api_version: API_VERSION,
            checks: vec![
                lemusync_api::Check {
                    name: "backend".into(),
                    ok: false,
                    detail: st.message().to_owned(),
                    code: Some(e.code().into()),
                },
                lemusync_api::Check {
                    name: "repo".into(),
                    ok: false,
                    detail: String::new(),
                    code: Some("skipped".into()),
                },
            ],
        }
    }

    #[test]
    fn doctor_failures_are_localized_with_provider_text_only_in_details() {
        use lemusync_store::ErrorClass;
        for lang in ["en", "es"] {
            let t = I18n::new(lang);
            for class in [
                ErrorClass::Transient,
                ErrorClass::Quota,
                ErrorClass::Auth,
                ErrorClass::Permanent,
            ] {
                let lines = doctor_lines(&t, &report(class));
                let (backend, details) = &lines[0];
                assert!(
                    !backend.contains("Unexpected") && !backend.contains("http"),
                    "{backend}"
                );
                assert_eq!(
                    backend,
                    &t.t(
                        "doctor-check",
                        &[
                            ("status", s(t.t("doctor-fail", &[]))),
                            ("name", s("backend".to_owned())),
                            ("detail", s(error_text(&t, &store_error(class)))),
                        ],
                    )
                );
                let details = details.as_ref().unwrap();
                assert!(details.contains("Unexpected"), "{details}");
                assert!(!details.contains("FAKESIG123"), "{details}");
                assert!(!details.contains('\u{1b}'), "{details}");
                let (repo, repo_details) = &lines[1];
                assert!(
                    repo_details.is_none() && !repo.contains("Unexpected"),
                    "{repo}"
                );
                assert!(repo.contains(&t.t("doctor-skip", &[])), "{repo}");
            }
        }
        let en = doctor_lines(&I18n::new("en"), &report(ErrorClass::Auth));
        assert!(en[0].0.contains("access key"), "S3 fix named: {}", en[0].0);
    }

    #[test]
    fn doctor_json_has_code_and_detail_only_on_failures() {
        let v = serde_json::to_value(report(lemusync_store::ErrorClass::Auth)).unwrap();
        assert_eq!(v["checks"][0]["code"], "backend_auth");
        assert!(
            v["checks"][0]["detail"]
                .as_str()
                .unwrap()
                .contains("REDACTED")
        );
        let ok = lemusync_api::Check {
            name: "x".into(),
            ok: true,
            detail: String::new(),
            code: None,
        };
        assert!(serde_json::to_value(ok).unwrap().get("code").is_none());
    }

    #[test]
    fn non_storage_doctor_failures_use_their_key_message() {
        let r = DoctorReport {
            api_version: API_VERSION,
            checks: vec![lemusync_api::Check {
                name: "keystore".into(),
                ok: false,
                detail: "prompt_needed".into(),
                code: Some("secrets".into()),
            }],
        };
        for lang in ["en", "es"] {
            let t = I18n::new(lang);
            let lines = doctor_lines(&t, &r);
            assert!(!lines[0].0.contains("prompt_needed"), "{}", lines[0].0);
            assert!(lines[0].1.is_none());
        }
    }
}
