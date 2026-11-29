//! Dolphin (`GameCube` memory card folder): one `.gci` file per game, no accounts (D51).
//! Fake data from profiles/fixtures/dolphin only.
#![allow(clippy::unwrap_used)] // tests: a failure here is a failed test

mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use common::env_with;
use lemusync_api::StreamAction;
use lemusync_engine::{
    Engine, FakeProbe, JoinSecret, MapChoice, MapOutcome, MemorySecrets, SyncOptions, fsx,
};

const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../profiles/fixtures/dolphin/flatpak-gci-default"
);
const APP: &str = ".var/app/org.DolphinEmu.dolphin-emu";
const ZELDA: &str = "01-GZ2E-gczelda2.gci";
const SONIC: &str = "8P-GSAE-sonicadv.gci";

struct Pc {
    app: PathBuf,
    probe: Arc<FakeProbe>,
    engine: Engine,
}

impl Pc {
    fn card(&self) -> PathBuf {
        self.app.join("data/dolphin-emu/GC/USA/Card A")
    }

    /// A Flatpak Dolphin under `root/home`. `fixture` copies the fixture's two saves; otherwise
    /// the card folder is empty.
    fn new(root: &Path, fixture: bool) -> Self {
        let app = root.join("home").join(APP);
        if fixture {
            fsx::copy_tree(&Path::new(FIXTURE).join("data"), &app.join("data")).unwrap();
            fsx::copy_tree(&Path::new(FIXTURE).join("config"), &app.join("config")).unwrap();
        } else {
            std::fs::create_dir_all(app.join("data/dolphin-emu/GC/USA/Card A")).unwrap();
        }
        let probe = Arc::new(FakeProbe::default());
        let mut engine = Engine::open(env_with(
            root,
            probe.clone(),
            Arc::new(MemorySecrets::default()),
        ))
        .unwrap();
        engine.grant_add(&app).unwrap();
        Self { app, probe, engine }
    }

    async fn sync(&mut self) -> lemusync_api::SyncReport {
        self.engine.confirm_first_sync().unwrap();
        self.engine
            .sync(SyncOptions { dry_run: false })
            .await
            .unwrap()
    }
}

fn actions(r: &lemusync_api::SyncReport) -> Vec<(String, StreamAction)> {
    r.streams
        .iter()
        .map(|s| (s.game.clone(), s.action))
        .collect()
}

#[tokio::test]
async fn scan_finds_the_flatpak_install_with_one_implicit_account() {
    let root = tempfile::tempdir().unwrap();
    let mut pc = Pc::new(root.path(), true);
    let report = pc.engine.scan().await.unwrap();
    let dolphin = report
        .installs
        .iter()
        .find(|i| i.emulator == "dolphin")
        .unwrap();
    assert!(dolphin.granted);
    assert_eq!(dolphin.accounts.len(), 1);
    assert_eq!(dolphin.accounts[0].id, "main");
    let games: Vec<&str> = dolphin.saves.iter().map(|s| s.game.as_str()).collect();
    let expected: toml::Value =
        toml::from_str(&std::fs::read_to_string(Path::new(FIXTURE).join("expected.toml")).unwrap())
            .unwrap();
    let want: Vec<&str> = expected["stream"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["game"].as_str().unwrap())
        .collect();
    assert_eq!(games, want);
    assert!(dolphin.saves.iter().all(|s| s.files == 1 && !s.orphaned));
}

#[tokio::test]
async fn one_file_per_game_syncs_restores_and_never_touches_its_neighbours() {
    let root = tempfile::tempdir().unwrap();
    let remote = root.path().join("remote");
    let mut a = Pc::new(&root.path().join("a"), true);
    a.engine.backend_add_fs(&remote).unwrap();
    a.engine.init("pass phrase").await.unwrap();
    a.engine.players_add("Ana").await.unwrap();
    let mapped = a
        .engine
        .accounts_map("Ana", "dolphin", "main", MapChoice::Ask)
        .await
        .unwrap();
    assert!(matches!(mapped, MapOutcome::Mapped));
    assert!(
        a.engine
            .accounts_map("Ana", "dolphin", "nobody", MapChoice::Ask)
            .await
            .is_err(),
        "the only account is the install"
    );

    let first = a.sync().await;
    assert_eq!(
        actions(&first),
        [
            ("01-gz2e-gczelda2".to_owned(), StreamAction::Upload),
            ("8p-gsae-sonicadv".to_owned(), StreamAction::Upload),
        ]
    );
    assert!(first.streams.iter().all(|s| s.files == 1));
    assert!(first.streams.iter().all(|s| s.done));
    let status = a.engine.status().await.unwrap();
    assert_eq!(status.streams.len(), 2);
    assert!(
        status
            .streams
            .iter()
            .all(|s| s.account.as_deref() == Some("main"))
    );

    // Editing one game's file uploads that game only.
    std::fs::write(a.card().join(ZELDA), b"zelda: second save").unwrap();
    let second = a.sync().await;
    let by_game = actions(&second);
    assert_eq!(by_game[0].1, StreamAction::Upload);
    assert_eq!(by_game[1].1, StreamAction::Nothing);
    let history = a
        .engine
        .history("Ana", "dolphin", "01-gz2e-gczelda2")
        .await
        .unwrap();
    assert_eq!(history.versions.len(), 2);
    assert_eq!(history.versions[0].files, 1);

    // A second PC with an unrelated card file: the sync fast-forwards both games and leaves it.
    let mut b = Pc::new(&root.path().join("b"), false);
    std::fs::write(b.card().join("Not A Key.gci"), b"not synced").unwrap();
    b.engine.backend_add_fs(&remote).unwrap();
    b.engine
        .join(JoinSecret::Passphrase("pass phrase".into()))
        .await
        .unwrap();
    b.engine
        .accounts_map("Ana", "dolphin", "main", MapChoice::Ask)
        .await
        .unwrap();
    let pulled = b.sync().await;
    assert!(
        actions(&pulled)
            .iter()
            .all(|(_, a)| *a == StreamAction::FastForward),
        "{:?}",
        actions(&pulled)
    );
    assert_eq!(
        std::fs::read(b.card().join(ZELDA)).unwrap(),
        b"zelda: second save"
    );
    assert_eq!(
        std::fs::read(b.card().join("Not A Key.gci")).unwrap(),
        b"not synced",
        "a neighbour in the shared card folder is never read, replaced or deleted"
    );
    assert!(b.card().join(SONIC).exists(), "the file keeps its own name");

    // Restore the first version over the newer file: a backup of that file only, first.
    let first_version = history.versions[1].id.clone();
    let r = b
        .engine
        .restore("Ana", "dolphin", "01-gz2e-gczelda2", &first_version)
        .await
        .unwrap();
    assert!(r.done);
    assert_ne!(
        std::fs::read(b.card().join(ZELDA)).unwrap(),
        b"zelda: second save"
    );
    assert_eq!(
        std::fs::read(b.card().join("Not A Key.gci")).unwrap(),
        b"not synced"
    );
    let backups = b
        .engine
        .history("Ana", "dolphin", "01-gz2e-gczelda2")
        .await
        .unwrap()
        .backups;
    assert!(backups.iter().any(|n| n.ends_with("-pre-restore")));
}

#[tokio::test]
async fn a_running_dolphin_is_left_alone() {
    let root = tempfile::tempdir().unwrap();
    let mut a = Pc::new(root.path(), true);
    a.engine
        .backend_add_fs(&root.path().join("remote"))
        .unwrap();
    a.engine.init("pass phrase").await.unwrap();
    a.engine.players_add("Ana").await.unwrap();
    a.engine
        .accounts_map("Ana", "dolphin", "main", MapChoice::Ask)
        .await
        .unwrap();
    a.probe.set(true);
    let r = a.sync().await;
    assert!(r.streams.iter().all(|s| s.action == StreamAction::Skipped));
}
