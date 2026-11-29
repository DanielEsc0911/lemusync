//! `OsLauncher` runs real processes. Kept in its own test binary: a fork while another test
//! holds the state lock would briefly share that lock with the child.
#![allow(clippy::unwrap_used)] // tests: a failure here is a failed test

use std::ffi::OsString;

use lemusync_engine::{Launcher, OsLauncher};

#[test]
fn the_os_launcher_runs_argv_without_a_shell() {
    let argv: Vec<OsString> = ["sh", "-c", "exit 3"].map(OsString::from).into();
    assert_eq!(OsLauncher.spawn(&argv).unwrap().wait().unwrap(), 3);
    // One argument with shell syntax stays one argument: `true` ignores it and exits 0.
    let argv: Vec<OsString> = ["true", "; exit 7"].map(OsString::from).into();
    assert_eq!(OsLauncher.spawn(&argv).unwrap().wait().unwrap(), 0);
    assert!(OsLauncher.spawn(&[]).is_err());
}

/// D56 with a fake `flatpak` (V-LIB-1 is the live check): the argv `launch_argv` builds for a
/// Flatpak Dolphin reaches the program word for word, one element each, and the wait ends
/// when it exits. The fake stands in for `flatpak` by absolute path; nothing reads `PATH`.
#[cfg(unix)]
#[test]
fn a_flatpak_install_starts_as_flatpak_run_with_the_profile_args() {
    use std::os::unix::fs::PermissionsExt;

    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    let app = home.join(".var/app/org.DolphinEmu.dolphin-emu");
    std::fs::create_dir_all(app.join("data/dolphin-emu")).unwrap();
    std::fs::create_dir_all(app.join("config/dolphin-emu")).unwrap();
    let roms = root.path().join("ROMS");
    std::fs::create_dir_all(&roms).unwrap();
    let mut disc = vec![0u8; 0x200];
    disc[..6].copy_from_slice(b"GZ2E01");
    disc[0x1C..0x20].copy_from_slice(&[0xC2, 0x33, 0x9F, 0x3D]);
    let game = roms.join("Zelda \"TP\"; $(x).iso");
    std::fs::write(&game, disc).unwrap();
    std::fs::write(
        app.join("config/dolphin-emu/Dolphin.ini"),
        format!("[General]\nISOPaths = 1\nISOPath0 = {}\n", roms.display()),
    )
    .unwrap();
    let out = root.path().join("args.txt");
    // D56 finds `flatpak` only at absolute paths: `Locations::under` puts it at <root>/bin.
    let fake = lemusync_engine::Locations::under(root.path())
        .flatpak
        .remove(0);
    std::fs::create_dir_all(fake.parent().unwrap()).unwrap();
    std::fs::write(
        &fake,
        format!(
            "#!/bin/sh\nfor a in \"$@\"; do printf '%s\\n' \"$a\"; done > '{}'\nexit 4\n",
            out.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();

    let argv = {
        let env = lemusync_engine::EngineEnv {
            locations: lemusync_engine::Locations::under(root.path()),
            secrets: std::sync::Arc::new(lemusync_engine::MemorySecrets::default()),
            processes: std::sync::Arc::new(lemusync_engine::FakeProbe::default()),
            kdf: lemusync_crypto::KdfParams {
                m_kib: 19_456,
                t: 1,
                p: 1,
            },
        };
        let mut engine = lemusync_engine::Engine::open(env).unwrap();
        engine.grant_add(&app).unwrap();
        engine.launch_argv("dolphin", "01-gz2e", "main").unwrap()
    };
    assert_eq!(argv[0], fake.as_os_str());
    assert_eq!(OsLauncher.spawn(&argv).unwrap().wait().unwrap(), 4);
    let got = std::fs::read_to_string(&out).unwrap();
    let want = format!(
        "run\norg.DolphinEmu.dolphin-emu\n-b\n-e\n{}\n",
        game.display()
    );
    assert_eq!(got, want);
}
