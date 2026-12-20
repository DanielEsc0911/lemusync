//! The notifications the daemon sends, localised. Pure. Policy:
//! docs/specs/ui/status-and-notifications.md §Notification policy (coalescing is the
//! caller's job). Action ids are stable English; labels are localised.
//!
//! Only actions the daemon can carry out are offered (F2): "Wait" on a foreign lease (the
//! daemon polls the lease and tells the player when it's free). "Review" and "Open" need the
//! desktop app (Phase 3) and are not shown until then; the texts point at the CLI instead.

use crate::i18n::{I18n, s};
use crate::platform::{Notice, NoticeKind};
use lemusync_engine::NotificationSettings;

/// Action id carried back with a click.
pub const ACTION_WAIT: &str = "wait";

/// What happened that needs the player.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoticeEvent {
    Conflict {
        game: String,
    },
    ForeignLease {
        game: String,
        device: String,
    },
    AuthError,
    QuotaError,
    /// Watch mode: another device has a newer save; it updates once the emulator closes.
    RemoteNewer {
        game: String,
        device: String,
        emulator: String,
    },
    /// After "Wait": the lease another device held is gone.
    LeaseFree {
        game: String,
    },
    /// "Play" from the tray didn't launch; `reason` is already localised.
    PlayFailed {
        game: String,
        reason: String,
    },
    /// "Open library" from the tray couldn't start the desktop app; `error` is the OS's.
    OpenLibraryFailed {
        error: String,
    },
}

/// The `notifications.<class>` switch that gates a notice (D69).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeClass {
    ConflictDetected,
    LeaseWarning,
    RemoteNewer,
    /// Errors the player must act on or asked for (auth, quota, a failed "Play" or "Open
    /// library"): no switch turns them off, not even `notifications.enabled`, so a problem
    /// is never hidden (B3).
    Always,
}

/// Which switch gates `ev`. Exhaustive on purpose: a new notice must pick its class.
#[must_use]
pub fn class_of(ev: &NoticeEvent) -> NoticeClass {
    match ev {
        NoticeEvent::Conflict { .. } => NoticeClass::ConflictDetected,
        NoticeEvent::ForeignLease { .. } | NoticeEvent::LeaseFree { .. } => {
            NoticeClass::LeaseWarning
        }
        NoticeEvent::RemoteNewer { .. } => NoticeClass::RemoteNewer,
        NoticeEvent::AuthError
        | NoticeEvent::QuotaError
        | NoticeEvent::PlayFailed { .. }
        | NoticeEvent::OpenLibraryFailed { .. } => NoticeClass::Always,
    }
}

/// Whether `notifications.*` lets `ev` through: the master switch off silences every class
/// with a switch; each class has its own; [`NoticeClass::Always`] is never silenced.
#[must_use]
pub fn allowed(s: &NotificationSettings, ev: &NoticeEvent) -> bool {
    match class_of(ev) {
        NoticeClass::Always => true,
        NoticeClass::ConflictDetected => s.enabled && s.conflict_detected,
        NoticeClass::LeaseWarning => s.enabled && s.lease_warning,
        NoticeClass::RemoteNewer => s.enabled && s.remote_newer,
    }
}

/// The window in which one stream's notification of one kind is sent once
/// (status-and-notifications §Notification policy).
pub const COALESCE_MS: u64 = 5 * 60_000;

/// Coalesces bursts: one notification per stream per event type per [`COALESCE_MS`].
#[derive(Debug, Default)]
pub struct Coalescer {
    last: std::collections::HashMap<(String, &'static str), u64>,
}

impl Coalescer {
    /// True when a notification for `(stream, kind)` may go out at `now_ms`; records it.
    pub fn allow(&mut self, stream: &str, kind: &'static str, now_ms: u64) -> bool {
        let key = (stream.to_owned(), kind);
        if self
            .last
            .get(&key)
            .is_some_and(|t| now_ms.saturating_sub(*t) < COALESCE_MS)
        {
            return false;
        }
        self.last.insert(key, now_ms);
        true
    }
}

#[must_use]
pub fn notice(ev: &NoticeEvent, t: &I18n) -> Notice {
    let action = |id: &str, key: &str| (id.to_owned(), t.t(key, &[]));
    match ev {
        NoticeEvent::Conflict { game } => Notice {
            kind: NoticeKind::Attention,
            title: t.t("notice-conflict-title", &[("game", s(game.clone()))]),
            body: t.t("notice-conflict-body", &[]),
            actions: vec![],
        },
        NoticeEvent::ForeignLease { game, device } => Notice {
            kind: NoticeKind::Attention,
            title: t.t(
                "notice-foreign-lease-title",
                &[("game", s(game.clone())), ("device", s(device.clone()))],
            ),
            body: t.t("notice-foreign-lease-body", &[]),
            actions: vec![action(ACTION_WAIT, "notice-action-wait")],
        },
        NoticeEvent::AuthError => Notice {
            kind: NoticeKind::Error,
            title: t.t("status-error-auth", &[]),
            body: t.t("notice-auth-body", &[]),
            actions: vec![],
        },
        NoticeEvent::RemoteNewer {
            game,
            device,
            emulator,
        } => Notice {
            kind: NoticeKind::Attention,
            title: t.t(
                "notice-remote-newer-title",
                &[("game", s(game.clone())), ("device", s(device.clone()))],
            ),
            body: t.t(
                "notice-remote-newer-body",
                &[("emulator", s(emulator.clone()))],
            ),
            actions: vec![],
        },
        NoticeEvent::QuotaError => Notice {
            kind: NoticeKind::Error,
            title: t.t("status-error-quota", &[]),
            body: t.t("notice-quota-body", &[]),
            actions: vec![],
        },
        NoticeEvent::LeaseFree { game } => Notice {
            kind: NoticeKind::Info,
            title: t.t("notice-lease-free-title", &[("game", s(game.clone()))]),
            body: t.t("notice-lease-free-body", &[]),
            actions: vec![],
        },
        NoticeEvent::PlayFailed { game, reason } => Notice {
            kind: NoticeKind::Error,
            title: t.t("notice-play-failed-title", &[("game", s(game.clone()))]),
            body: reason.clone(),
            actions: vec![],
        },
        NoticeEvent::OpenLibraryFailed { error } => Notice {
            kind: NoticeKind::Error,
            title: t.t("notice-open-library-failed-title", &[]),
            body: t.t(
                "notice-open-library-failed-body",
                &[("error", s(error.clone()))],
            ),
            actions: vec![],
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_events() -> Vec<NoticeEvent> {
        let g = || "BotW".to_owned();
        vec![
            NoticeEvent::Conflict { game: g() },
            NoticeEvent::ForeignLease {
                game: g(),
                device: "Deck".into(),
            },
            NoticeEvent::AuthError,
            NoticeEvent::QuotaError,
            NoticeEvent::RemoteNewer {
                game: g(),
                device: "Deck".into(),
                emulator: "Cemu".into(),
            },
            NoticeEvent::LeaseFree { game: g() },
            NoticeEvent::PlayFailed {
                game: g(),
                reason: "x".into(),
            },
            NoticeEvent::OpenLibraryFailed { error: "x".into() },
        ]
    }

    fn shown(s: NotificationSettings) -> Vec<NoticeClass> {
        all_events()
            .iter()
            .filter(|e| allowed(&s, e))
            .map(class_of)
            .collect()
    }

    #[test]
    fn defaults_show_everything() {
        assert_eq!(shown(NotificationSettings::default()).len(), 8);
    }

    #[test]
    fn master_off_silences_every_switchable_class_but_never_errors() {
        let s = NotificationSettings {
            enabled: false,
            ..Default::default()
        };
        let shown = shown(s);
        assert_eq!(shown.len(), 4);
        assert!(shown.iter().all(|c| *c == NoticeClass::Always));
    }

    #[test]
    fn each_class_switch_gates_only_its_notices() {
        let d = NotificationSettings::default();
        let off = |s: NotificationSettings| {
            all_events()
                .into_iter()
                .filter(|e| !allowed(&s, e))
                .map(|e| class_of(&e))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            off(NotificationSettings {
                conflict_detected: false,
                ..d
            }),
            [NoticeClass::ConflictDetected]
        );
        assert_eq!(
            off(NotificationSettings {
                lease_warning: false,
                ..d
            }),
            [NoticeClass::LeaseWarning; 2]
        );
        assert_eq!(
            off(NotificationSettings {
                remote_newer: false,
                ..d
            }),
            [NoticeClass::RemoteNewer]
        );
        // `synced` has no notice yet: it gates nothing here.
        assert_eq!(off(NotificationSettings { synced: true, ..d }), []);
    }

    #[test]
    fn every_notice_in_en_and_es() {
        let events = [
            NoticeEvent::Conflict {
                game: "BotW".into(),
            },
            NoticeEvent::ForeignLease {
                game: "BotW".into(),
                device: "Deck".into(),
            },
            NoticeEvent::AuthError,
            NoticeEvent::QuotaError,
            NoticeEvent::RemoteNewer {
                game: "BotW".into(),
                device: "Deck".into(),
                emulator: "Cemu".into(),
            },
            NoticeEvent::LeaseFree {
                game: "BotW".into(),
            },
            NoticeEvent::PlayFailed {
                game: "BotW".into(),
                reason: "Deck holds the lease".into(),
            },
            NoticeEvent::OpenLibraryFailed {
                error: "Permission denied".into(),
            },
        ];
        for lang in ["en", "es"] {
            let t = I18n::new(lang);
            for ev in &events {
                let n = notice(ev, &t);
                for text in [&n.title, &n.body]
                    .into_iter()
                    .chain(n.actions.iter().map(|(_, l)| l))
                {
                    assert!(!text.starts_with("notice-"), "{lang} {ev:?}: {text}");
                    assert!(text.chars().any(char::is_alphabetic));
                }
            }
        }
        let es = notice(&events[1], &I18n::new("es"));
        assert_eq!(es.title, "BotW está en uso en Deck");
        assert_eq!(es.actions[0], ("wait".into(), "Esperar".into()));
        let en = notice(&events[4], &I18n::new("en"));
        assert_eq!(en.body, "Close Cemu and LemuSync updates it.");
        // Only actions the daemon carries out (F2).
        for ev in &events {
            let n = notice(ev, &I18n::new("en"));
            assert!(n.actions.iter().all(|(id, _)| id == ACTION_WAIT), "{ev:?}");
        }
        assert_eq!(es.actions.len(), 1);
        let es = notice(&events[7], &I18n::new("es"));
        assert_eq!(es.title, "No se pudo abrir la biblioteca");
        assert!(es.body.ends_with("Permission denied"), "{}", es.body);
    }

    #[test]
    fn one_notice_per_stream_and_kind_per_five_minutes() {
        let mut c = Coalescer::default();
        assert!(c.allow("s1", "conflict", 0));
        assert!(!c.allow("s1", "conflict", COALESCE_MS - 1));
        assert!(c.allow("s1", "lease", 1));
        assert!(c.allow("s2", "conflict", 1));
        assert!(c.allow("s1", "conflict", COALESCE_MS));
    }
}
