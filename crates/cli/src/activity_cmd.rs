//! `lemusync activity [--since <dur>] [--kind <k>] [--limit N]`: the daemon's local activity
//! log, newest first (activity spec). It needs the daemon: the daemon owns the log (D67).

use clap::ValueEnum;
use fluent_bundle::FluentValue;
use lemusync_api::{ActivityEntry, ActivityKind, ActivityReport};

use crate::games_cmd::label;
use crate::i18n::{I18n, s};
use crate::timefmt::ago;

/// `--kind` values.
#[derive(Clone, Copy, ValueEnum)]
pub enum KindArg {
    Sync,
    Conflict,
    Restore,
    Resolve,
    Error,
}

impl From<KindArg> for ActivityKind {
    fn from(k: KindArg) -> Self {
        match k {
            KindArg::Sync => Self::Sync,
            KindArg::Conflict => Self::Conflict,
            KindArg::Restore => Self::Restore,
            KindArg::Resolve => Self::Resolve,
            KindArg::Error => Self::Error,
        }
    }
}

pub fn print(t: &I18n, r: &ActivityReport, now_ms: u64) {
    for l in render(t, r, now_ms) {
        println!("{l}");
    }
}

fn kind_key(k: ActivityKind) -> &'static str {
    match k {
        ActivityKind::Sync => "activity-kind-sync",
        ActivityKind::Conflict => "activity-kind-conflict",
        ActivityKind::Restore => "activity-kind-restore",
        ActivityKind::Resolve => "activity-kind-resolve",
        ActivityKind::Error => "activity-kind-error",
    }
}

fn line(t: &I18n, e: &ActivityEntry, now_ms: u64) -> String {
    let (n, unit) = ago(now_ms.saturating_sub(e.ts_ms) / 1000);
    let when = t.t(
        "activity-ago",
        &[("ago", FluentValue::from(n)), ("unit", s(unit))],
    );
    let mut out = format!("{when} · {}", t.t(kind_key(e.kind), &[]));
    // `label` strips terminal control characters from log text (B2).
    for part in [&e.game, &e.player, &e.detail, &e.code]
        .into_iter()
        .flatten()
    {
        out.push_str(" · ");
        out.push_str(&label(None, part));
    }
    out
}

/// One line per entry, newest first.
fn render(t: &I18n, r: &ActivityReport, now_ms: u64) -> Vec<String> {
    if r.entries.is_empty() {
        return vec![t.t("activity-none", &[])];
    }
    r.entries.iter().map(|e| line(t, e, now_ms)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use lemusync_api::API_VERSION;

    fn entry(kind: ActivityKind, ago_ms: u64) -> ActivityEntry {
        ActivityEntry {
            format: 1,
            ts_ms: 1_000_000_000 - ago_ms,
            kind,
            game: None,
            emulator: None,
            player: None,
            device: None,
            detail: None,
            code: None,
        }
    }

    fn report() -> ActivityReport {
        let mut sync = entry(ActivityKind::Sync, 30_000);
        sync.game = Some("botw".into());
        sync.player = Some("Ana".into());
        let mut err = entry(ActivityKind::Error, 2 * 3_600_000);
        err.detail = Some("storage offline".into());
        err.code = Some("backend_offline".into());
        ActivityReport {
            api_version: API_VERSION,
            entries: vec![sync, err, entry(ActivityKind::Conflict, 3 * 86_400_000)],
        }
    }

    fn plain(v: Vec<String>) -> Vec<String> {
        v.into_iter()
            .map(|l| l.replace(['\u{2068}', '\u{2069}'], ""))
            .collect()
    }

    #[test]
    fn renders_one_line_per_entry_in_english() {
        assert_eq!(
            plain(render(&I18n::new("en"), &report(), 1_000_000_000)),
            [
                "30 s ago · Synced · botw · Ana",
                "2 h ago · Error · storage offline · backend_offline",
                "3 d ago · Conflict",
            ]
        );
    }

    #[test]
    fn renders_in_spanish() {
        assert_eq!(
            plain(render(&I18n::new("es"), &report(), 1_000_000_000)),
            [
                "hace 30 s · Sincronizado · botw · Ana",
                "hace 2 h · Error · storage offline · backend_offline",
                "hace 3 d · Conflicto",
            ]
        );
    }

    #[test]
    fn empty_report_says_so() {
        let r = ActivityReport {
            api_version: API_VERSION,
            entries: vec![],
        };
        assert_eq!(render(&I18n::new("en"), &r, 0), ["No activity yet."]);
    }
}
