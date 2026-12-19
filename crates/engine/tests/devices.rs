//! `Engine::devices` and `refresh_last_seen` across two simulated PCs (D68).
#![allow(clippy::unwrap_used)] // tests: a failure here is a failed test

mod common;

use common::{Pc, join};

#[tokio::test]
async fn two_devices_list_each_other_and_refresh_moves_last_seen() {
    let root = tempfile::tempdir().unwrap();
    let remote = root.path().join("remote");
    let mut a = Pc::new(&root.path().join("a"), true, b"s");
    let mut b = Pc::new(&root.path().join("b"), false, b"s");
    a.engine.backend_add_fs(&remote).unwrap();
    a.engine.init("pass phrase").await.unwrap();
    join(&mut b, &remote).await;
    let r = a.engine.devices().await.unwrap();
    assert_eq!(r.devices.len(), 2);
    assert!(r.devices[0].this_device && !r.devices[1].this_device);
    let first = r.devices[0].last_seen_ms.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    a.engine.refresh_last_seen().await.unwrap();
    let r2 = b.engine.devices().await.unwrap();
    let a_seen = r2.devices.iter().find(|d| !d.this_device).unwrap();
    assert!(a_seen.last_seen_ms.unwrap() > first);
    assert_eq!(a_seen.sessions.len(), 0);
}

#[tokio::test]
async fn refresh_never_recreates_a_missing_record() {
    let root = tempfile::tempdir().unwrap();
    let remote = root.path().join("remote");
    let mut a = Pc::new(&root.path().join("a"), true, b"s");
    a.engine.backend_add_fs(&remote).unwrap();
    a.engine.init("pass phrase").await.unwrap();
    std::fs::remove_dir_all(remote.join("lemusync/devices")).unwrap();
    a.engine.refresh_last_seen().await.unwrap();
    assert_eq!(a.engine.devices().await.unwrap().devices.len(), 0);
}
