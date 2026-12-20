//! `ui.*` and `notifications.*` config keys (config-and-cli §Config file, D69).
#![allow(clippy::unwrap_used)]

mod common;

use common::Pc;
use lemusync_engine::{EngineError, Language, Theme};
use serde_json::json;

fn usage(r: Result<(), EngineError>) -> String {
    match r {
        Err(EngineError::Usage(s)) => s,
        other => panic!("{other:?}"),
    }
}

fn pc() -> (tempfile::TempDir, Pc) {
    let root = tempfile::tempdir().unwrap();
    let mut pc = Pc::new(&root.path().join("a"), false, b"save");
    pc.engine
        .backend_add_fs(&root.path().join("remote"))
        .unwrap();
    (root, pc)
}

#[test]
fn defaults_then_valid_values_persist_and_round_trip() {
    let (_r, mut pc) = pc();
    let e = &mut pc.engine;
    assert_eq!(e.config_get("ui.theme").unwrap(), json!("system"));
    assert_eq!(e.config_get("ui.language").unwrap(), json!("system"));
    assert_eq!(e.config_get("notifications.enabled").unwrap(), json!(true));
    assert_eq!(e.config_get("notifications.synced").unwrap(), json!(false));
    assert_eq!(
        e.config_get("notifications.remote_newer").unwrap(),
        json!(true)
    );
    for t in ["system", "light", "dark", "hc-light", "hc-dark"] {
        e.config_set("ui.theme", &[t.into()]).unwrap();
        assert_eq!(e.config_get("ui.theme").unwrap(), json!(t));
    }
    e.config_set("ui.theme", &["dark".into()]).unwrap();
    e.config_set("ui.language", &["es".into()]).unwrap();
    e.config_set("notifications.enabled", &["false".into()])
        .unwrap();
    e.config_set("notifications.synced", &["true".into()])
        .unwrap();
    // Persisted: the file on disk parses back to the same values.
    let text = std::fs::read_to_string(e.config_path()).unwrap();
    let c = lemusync_engine::LocalConfig::parse(&text).unwrap();
    assert_eq!(c.ui.theme, Theme::Dark);
    assert_eq!(c.ui.language, Language::Es);
    assert!(!c.notifications.enabled && c.notifications.synced);
    assert_eq!(
        e.config_get("ui").unwrap(),
        json!({"theme": "dark", "language": "es", "games.sort": "attention"})
    );
    e.config_unset("ui.theme").unwrap();
    assert_eq!(e.config_get("ui.theme").unwrap(), json!("system"));
}

#[test]
fn invalid_values_and_unknown_classes_are_rejected_and_leave_the_file() {
    let (_r, mut pc) = pc();
    let e = &mut pc.engine;
    let before = std::fs::read_to_string(e.config_path()).unwrap();
    assert_eq!(
        usage(e.config_set("ui.theme", &["nope".into()])),
        "config_bad_value:ui.theme"
    );
    assert_eq!(
        usage(e.config_set("ui.theme", &["Dark".into()])),
        "config_bad_value:ui.theme"
    );
    assert_eq!(
        usage(e.config_set("ui.language", &["fr".into()])),
        "config_bad_value:ui.language"
    );
    assert_eq!(
        usage(e.config_set("notifications.enabled", &["yes".into()])),
        "config_bad_value:notifications.enabled"
    );
    assert_eq!(
        usage(e.config_set("notifications.foo", &["true".into()])),
        "config_unknown_key:notifications.foo"
    );
    assert_eq!(
        usage(e.config_set("ui.other", &["x".into()])),
        "config_unknown_key:ui.other"
    );
    assert_eq!(std::fs::read_to_string(e.config_path()).unwrap(), before);
}

#[test]
fn hand_edited_bad_values_are_a_config_error_and_comments_survive_set() {
    let (_r, mut pc) = pc();
    let e = &mut pc.engine;
    let path = e.config_path();
    let text = std::fs::read_to_string(&path).unwrap();
    for bad in [
        "[ui]\ntheme = \"nope\"\n",
        "[ui.games]\nsort = \"played\"\n",
        "[ui]\nlanguage = \"fr\"\n",
        "[notifications]\nenabled = \"yes\"\n",
    ] {
        assert!(matches!(
            lemusync_engine::LocalConfig::parse(&format!("{text}\n{bad}")),
            Err(EngineError::Config(_))
        ));
    }
    std::fs::write(
        &path,
        format!("# mine\n{text}\n[ui]\n# pick one\ntheme = \"light\"\n"),
    )
    .unwrap();
    let root = pc.root.clone();
    drop(pc);
    let mut pc2 = Pc::attach(&root, false);
    let e = &mut pc2.engine;
    e.config_set("ui.theme", &["dark".into()]).unwrap();
    e.config_set("notifications.enabled", &["false".into()])
        .unwrap();
    let saved = std::fs::read_to_string(&path).unwrap();
    assert!(saved.starts_with("# mine\n"), "{saved}");
    assert!(saved.contains("# pick one\ntheme = \"dark\""), "{saved}");
}

#[test]
fn an_untouched_config_writes_no_ui_or_notifications_section() {
    // B3: an older build rejects unknown sections, so defaults are never written.
    let (_r, mut pc) = pc();
    let e = &mut pc.engine;
    let text = std::fs::read_to_string(e.config_path()).unwrap();
    assert!(
        !text.contains("[ui]") && !text.contains("[notifications]"),
        "{text}"
    );
    assert_eq!(
        e.config_get("notifications").unwrap(),
        json!({"enabled": true, "conflict_detected": true, "lease_warning": true,
               "remote_newer": true, "synced": false})
    );
    assert_eq!(
        e.config_get("ui").unwrap(),
        json!({"theme": "system", "language": "system", "games.sort": "attention"})
    );
}

#[test]
fn unknown_keys_written_by_a_later_build_still_load() {
    // A downgrade must not stop syncing over a cosmetic key (B3, D69).
    let (_r, pc) = pc();
    let text = std::fs::read_to_string(pc.engine.config_path()).unwrap();
    let later = format!("{text}\n[ui]\ndensity = \"compact\"\n[notifications]\nnew_class = true\n");
    lemusync_engine::LocalConfig::parse(&later).unwrap();
}

#[test]
fn unset_restores_every_default() {
    let (_r, mut pc) = pc();
    let e = &mut pc.engine;
    let mut keys = vec![
        "ui.theme".to_owned(),
        "ui.language".to_owned(),
        "notifications.enabled".to_owned(),
    ];
    keys.extend(
        lemusync_engine::NotificationSettings::CLASSES
            .iter()
            .map(|c| format!("notifications.{c}")),
    );
    let defaults: Vec<_> = keys.iter().map(|k| e.config_get(k).unwrap()).collect();
    for k in &keys {
        let v = if k.starts_with("ui.theme") {
            "dark"
        } else if k.starts_with("ui.") {
            "es"
        } else if e.config_get(k).unwrap() == json!(true) {
            "false"
        } else {
            "true"
        };
        e.config_set(k, &[v.into()]).unwrap();
        assert_ne!(
            e.config_get(k).unwrap(),
            defaults[keys.iter().position(|x| x == k).unwrap()]
        );
        e.config_unset(k).unwrap();
    }
    let after: Vec<_> = keys.iter().map(|k| e.config_get(k).unwrap()).collect();
    assert_eq!(after, defaults);
}

#[test]
fn games_sort_defaults_round_trips_and_refuses_bad_values() {
    let (_r, mut pc) = pc();
    let e = &mut pc.engine;
    assert_eq!(e.config_get("ui.games.sort").unwrap(), json!("attention"));
    for v in ["name", "synced", "attention"] {
        e.config_set("ui.games.sort", &[v.into()]).unwrap();
        assert_eq!(e.config_get("ui.games.sort").unwrap(), json!(v));
    }
    e.config_set("ui.games.sort", &["name".into()]).unwrap();
    let text = std::fs::read_to_string(e.config_path()).unwrap();
    assert!(lemusync_engine::LocalConfig::parse(&text).is_ok());
    assert_eq!(
        usage(e.config_set("ui.games.sort", &["bogus".into()])),
        "config_bad_value:ui.games.sort"
    );
    e.config_unset("ui.games.sort").unwrap();
    assert_eq!(e.config_get("ui.games.sort").unwrap(), json!("attention"));
}
