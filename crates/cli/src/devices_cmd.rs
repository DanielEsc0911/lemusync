//! `lemusync devices`: the devices of the repo and who is playing what (devices spec).

use fluent_bundle::FluentValue;
use lemusync_api::DevicesReport;

use crate::games_cmd::label;
use crate::i18n::{I18n, s};

pub fn print(t: &I18n, r: &DevicesReport, now_ms: u64) {
    for l in render(t, r, now_ms) {
        println!("{l}");
    }
}

/// The human lines, one per device and one per session under it.
fn render(t: &I18n, r: &DevicesReport, now_ms: u64) -> Vec<String> {
    if r.devices.is_empty() {
        return vec![t.t("devices-none", &[])];
    }
    let mut out = Vec::new();
    for d in &r.devices {
        let seen = d.last_seen_ms.map_or_else(
            || t.t("devices-seen-unknown", &[]),
            |ms| {
                let (n, unit) = ago(now_ms.saturating_sub(ms) / 1000);
                t.t(
                    "devices-seen",
                    &[("ago", FluentValue::from(n)), ("unit", s(unit))],
                )
            },
        );
        out.push(t.t(
            "devices-line",
            &[
                ("name", s(label(None, &d.name))),
                ("seen", s(seen)),
                ("this", s(if d.this_device { "yes" } else { "no" })),
            ],
        ));
        for x in &d.sessions {
            out.push(t.t(
                "devices-session",
                &[
                    ("player", s(label(None, &x.player))),
                    ("stream", s(label(None, &x.stream))),
                ],
            ));
        }
    }
    out
}

/// Seconds as the largest whole unit: `s`, `min`, `h` or `d` (the same symbols in en and es).
fn ago(secs: u64) -> (u64, &'static str) {
    match secs {
        0..60 => (secs, "s"),
        60..3_600 => (secs / 60, "min"),
        3_600..86_400 => (secs / 3_600, "h"),
        _ => (secs / 86_400, "d"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lemusync_api::{API_VERSION, DeviceInfo, DeviceSession};

    fn report() -> DevicesReport {
        let dev = |name: &str, seen: Option<u64>, this: bool| DeviceInfo {
            id: format!("id-{name}"),
            name: name.into(),
            last_seen_ms: seen,
            this_device: this,
            sessions: vec![],
        };
        let mut pc = dev("PC", Some(1_000_000_000 - 30_000), true);
        pc.sessions.push(DeviceSession {
            stream: "cemu/botw".into(),
            player: "Ana".into(),
            game: "botw".into(),
            since_ms: 0,
        });
        DevicesReport {
            api_version: API_VERSION,
            devices: vec![
                pc,
                dev("Deck", Some(1_000_000_000 - 3 * 86_400_000), false),
                dev("Old", None, false),
                dev("Laptop", Some(1_000_000_000 - 2 * 3_600_000), false),
                dev("Pi", Some(1_000_000_000 - 5 * 60_000), false),
            ],
        }
    }

    #[test]
    fn renders_relative_times_this_device_and_sessions() {
        let plain = |v: Vec<String>| -> Vec<String> {
            v.into_iter()
                .map(|l| l.replace(['\u{2068}', '\u{2069}'], ""))
                .collect()
        };
        assert_eq!(
            plain(render(&I18n::new("en"), &report(), 1_000_000_000)),
            [
                "PC · seen 30 s ago (this device)",
                "  playing: cemu/botw · Ana",
                "Deck · seen 3 d ago",
                "Old · last seen unknown",
                "Laptop · seen 2 h ago",
                "Pi · seen 5 min ago",
            ]
        );
        assert_eq!(
            plain(render(&I18n::new("es"), &report(), 1_000_000_000))[2..4],
            [
                "Deck · visto hace 3 d",
                "Old · visto por última vez: desconocido"
            ]
        );
    }
}
