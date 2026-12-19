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
        json!({"theme": "dark", "language": "es"})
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
        "[ui]\nlanguage = \"fr\"\n",
        "[notifications]\nfoo = true\n",
        "[notifications]\nenabled = \"yes\"\n",
    ] {
        assert!(matches!(
            lemusync_engine::LocalConfig::parse(&format!("{text}\n{bad}")),
            Err(EngineError::Config(_))
        ));
    }
    std::fs::write(
        &path,
        format!("# mine\n{}", text.replace("theme =", "# pick one\ntheme =")),
    )
    .unwrap();
    e.config_set("ui.theme", &["dark".into()]).unwrap();
    e.config_set("notifications.enabled", &["false".into()])
        .unwrap();
    let saved = std::fs::read_to_string(&path).unwrap();
    assert!(saved.starts_with("# mine\n"), "{saved}");
    assert!(saved.contains("# pick one\ntheme = \"dark\""), "{saved}");
}
