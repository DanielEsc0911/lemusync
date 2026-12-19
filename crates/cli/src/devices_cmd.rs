//! `lemusync devices`: the devices of the repo and who is playing what (devices spec).

use lemusync_api::DevicesReport;

use crate::games_cmd::label;
use crate::i18n::{I18n, s};
use crate::output;

pub fn print(t: &I18n, r: &DevicesReport, now_ms: u64) {
    if r.devices.is_empty() {
        output::line(t, "devices-none", &[]);
    }
    for d in &r.devices {
        let seen = d.last_seen_ms.map_or_else(
            || t.t("devices-seen-unknown", &[]),
            |ms| {
                t.t(
                    "devices-seen",
                    &[(
                        "ago",
                        fluent_bundle::FluentValue::from(now_ms.saturating_sub(ms) / 1000),
                    )],
                )
            },
        );
        output::line(
            t,
            "devices-line",
            &[
                ("name", s(label(None, &d.name))),
                ("seen", s(seen)),
                ("this", s(if d.this_device { "yes" } else { "no" })),
            ],
        );
        for x in &d.sessions {
            output::line(
                t,
                "devices-session",
                &[
                    ("player", s(label(None, &x.player))),
                    ("stream", s(label(None, &x.stream))),
                ],
            );
        }
    }
}
