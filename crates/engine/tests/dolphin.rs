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
    /// The `flatpak` program `launch_argv` finds (D56: an absolute path, here a fake).
    flatpak: PathBuf,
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
        let flatpak = lemusync_engine::Locations::under(root).flatpak.remove(0);
        std::fs::create_dir_all(flatpak.parent().unwrap()).unwrap();
        std::fs::write(&flatpak, b"").unwrap();
        Self {
            app,
            flatpak,
            probe,
            engine,
        }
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

const TP: &str = "The Legend of Zelda Twilight Princess";
const FLATPAK_ID: &str = "org.DolphinEmu.dolphin-emu";

/// A synthetic RVZ: the container magic, then a `GameCube` disc header copy at 0x58.
fn rvz(path: &Path, id: &[u8], name: &str) {
    let mut f = vec![0u8; 0x58 + 0x80 + 64];
    f[..4].copy_from_slice(b"RVZ\x01");
    f[0x58..0x5E].copy_from_slice(id);
    f[0x74..0x78].copy_from_slice(&[0xC2, 0x33, 0x9F, 0x3D]);
    f[0x78..0x78 + name.len()].copy_from_slice(name.as_bytes());
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, f).unwrap();
}

impl Pc {
    /// Points Dolphin.ini's game list at `roms` (the way Dolphin 2609b writes it).
    fn list_games(&self, roms: &Path) {
        std::fs::write(
            self.app.join("config/dolphin-emu/Dolphin.ini"),
            format!(
                "[General]\nISOPaths = 1\nISOPath0 = {}\nUseGameCovers = True\n[Core]\nSIDevice0 = 6\n",
                roms.display()
            ),
        )
        .unwrap();
    }
}

#[tokio::test]
async fn games_lists_each_disc_by_its_save_prefix_and_launches_it_through_flatpak() {
    let root = tempfile::tempdir().unwrap();
    let mut pc = Pc::new(root.path(), true);
    let roms = root.path().join("ROMS");
    let tp = roms.join("Zelda TP; echo x.rvz");
    rvz(&tp, b"GZ2E01", TP);
    rvz(&roms.join("deeper/melee.rvz"), b"GALE01", "Melee");
    pc.list_games(&roms);

    let games = pc.engine.games_report().unwrap().games;
    let found: Vec<(&str, &str, Option<&str>)> = games
        .iter()
        .filter(|g| g.emulator == "dolphin")
        .map(|g| {
            (
                g.key.as_str(),
                g.path.as_deref().unwrap(),
                g.name.as_deref(),
            )
        })
        .collect();
    let tp_path = tp.display().to_string();
    assert_eq!(
        found,
        [("01-gz2e", tp_path.as_str(), Some(TP))],
        "one level: RecursiveISOPaths is off"
    );
    // A save stream finds its game's name through the key prefix.
    assert_eq!(
        pc.engine
            .game_name("dolphin", "01-GZ2E-gczelda2")
            .as_deref(),
        Some(TP)
    );
    assert_eq!(pc.engine.game_name("dolphin", "8p-gsae-sonicadv"), None);

    // No exe, a Flatpak install: `flatpak run <id>` (D56); a stream key launches its game.
    let want: Vec<std::ffi::OsString> = [pc.flatpak.clone().into_os_string()]
        .into_iter()
        .chain(["run", FLATPAK_ID, "-b", "-e"].into_iter().map(Into::into))
        .chain([tp.clone().into_os_string()])
        .collect();
    assert_eq!(
        pc.engine.launch_argv("dolphin", "01-gz2e", "main").unwrap(),
        want
    );
    assert_eq!(
        pc.engine
            .launch_argv("dolphin", "01-GZ2E-gczelda2", "main")
            .unwrap(),
        want
    );
    assert!(matches!(
        pc.engine.launch_argv("dolphin", "01-gz2ex-other", "main"),
        Err(lemusync_engine::EngineError::Usage(d)) if d == "game_not_found:emulators.dolphin.games.01-gz2ex-other"
    ));
    // A set exe always wins.
    pc.engine
        .config_set(
            "emulators.dolphin.exe",
            &["/opt/dolphin/dolphin-emu".into()],
        )
        .unwrap();
    let argv = pc.engine.launch_argv("dolphin", "01-gz2e", "main").unwrap();
    assert_eq!(argv[0], "/opt/dolphin/dolphin-emu");
    assert_eq!(argv[1..], want[3..]);

    // Recursive when Dolphin says so.
    let ini = pc.app.join("config/dolphin-emu/Dolphin.ini");
    let text = std::fs::read_to_string(&ini).unwrap();
    std::fs::write(
        &ini,
        text.replace("[General]\n", "[General]\nRecursiveISOPaths = True\n"),
    )
    .unwrap();
    let keys: Vec<String> = pc
        .engine
        .games()
        .unwrap()
        .into_iter()
        .filter(|g| g.emulator == "dolphin")
        .map(|g| g.key)
        .collect();
    assert_eq!(keys, ["01-gale", "01-gz2e"]);
}

#[tokio::test]
async fn a_native_install_without_exe_is_not_set_up() {
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("home/.local/share/dolphin-emu");
    std::fs::create_dir_all(&data).unwrap();
    let roms = root.path().join("ROMS");
    rvz(&roms.join("tp.rvz"), b"GZ2E01", TP);
    let config = root.path().join("home/.config/dolphin-emu");
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(
        config.join("Dolphin.ini"),
        format!("[General]\nISOPaths = 1\nISOPath0 = {}\n", roms.display()),
    )
    .unwrap();
    let mut engine = Engine::open(common::env(root.path())).unwrap();
    engine.grant_add(&data).unwrap();
    engine.grant_add(&config).unwrap();
    assert_eq!(
        engine.games().unwrap().len(),
        1,
        "native config folder read"
    );
    assert!(matches!(
        engine.launch_argv("dolphin", "01-gz2e", "main"),
        Err(lemusync_engine::EngineError::NotSetUp(_))
    ));
}

/// Records the argv and exits 0 at once.
#[derive(Default)]
struct Recorder(std::sync::Mutex<Vec<std::ffi::OsString>>);

struct Done;

impl lemusync_engine::Child for Done {
    fn wait(&mut self) -> std::io::Result<i32> {
        Ok(0)
    }
}

impl lemusync_engine::Launcher for Recorder {
    fn spawn(
        &self,
        argv: &[std::ffi::OsString],
    ) -> std::io::Result<Box<dyn lemusync_engine::Child>> {
        *self.0.lock().unwrap() = argv.to_vec();
        Ok(Box::new(Done))
    }
}

struct NoQuestions;

impl lemusync_engine::PlayPrompt for NoQuestions {
    fn lease_held(
        &self,
        _by: &str,
        _ago: u64,
        _stale: bool,
    ) -> Result<lemusync_engine::LeaseChoice, lemusync_engine::EngineError> {
        panic!("no other device")
    }

    fn conflict(
        &self,
        _c: &lemusync_api::ConflictInfo,
    ) -> Result<Option<lemusync_engine::VersionId>, lemusync_engine::EngineError> {
        panic!("no conflict")
    }
}

#[tokio::test]
async fn until_one_session_covers_every_save_play_needs_exactly_one_save_of_the_game() {
    let root = tempfile::tempdir().unwrap();
    let mut pc = Pc::new(root.path(), true);
    let roms = root.path().join("ROMS");
    rvz(&roms.join("tp.rvz"), b"GZ2E01", TP);
    rvz(&roms.join("melee.rvz"), b"GALE01", "Melee");
    pc.list_games(&roms);
    pc.engine
        .backend_add_fs(&root.path().join("remote"))
        .unwrap();
    pc.engine.init("pass phrase").await.unwrap();
    pc.engine.players_add("Ana").await.unwrap();
    pc.engine
        .accounts_map("Ana", "dolphin", "main", MapChoice::Ask)
        .await
        .unwrap();
    pc.sync().await;
    let short = std::time::Duration::from_millis(20);
    pc.engine.set_play_timings(short, short, short);

    // The catalog key and a stream key both reach the game's one save stream.
    for query in ["01-gz2e", "01-GZ2E-gczelda2"] {
        let launcher = Recorder::default();
        let r = pc
            .engine
            .play("Ana", "dolphin", query, &[], &NoQuestions, &launcher)
            .await
            .unwrap();
        assert_eq!(r.exit_code, 0);
        assert_eq!(r.uploaded.game, "01-gz2e-gczelda2", "{query}");
        assert_eq!(launcher.0.lock().unwrap()[2], FLATPAK_ID);
    }
    // No save yet, or several: a clear refusal before anything starts.
    let usage = |r: Result<lemusync_api::PlayReport, lemusync_engine::EngineError>| match r {
        Err(lemusync_engine::EngineError::Usage(d)) => d,
        other => panic!("{other:?}"),
    };
    let launcher = Recorder::default();
    assert_eq!(
        usage(
            pc.engine
                .play("Ana", "dolphin", "01-gale", &[], &NoQuestions, &launcher)
                .await
        ),
        "play_no_save:dolphin/01-gale"
    );
    std::fs::write(pc.card().join("01-GZ2E-gczelda.gci"), b"second file").unwrap();
    pc.sync().await;
    assert_eq!(
        usage(
            pc.engine
                .play("Ana", "dolphin", "01-gz2e", &[], &NoQuestions, &launcher)
                .await
        ),
        "play_many_saves:01-gz2e-gczelda, 01-gz2e-gczelda2"
    );
    assert!(launcher.0.lock().unwrap().is_empty(), "nothing launched");
    // A save stream key still names that one save.
    let r = pc
        .engine
        .play(
            "Ana",
            "dolphin",
            "01-GZ2E-gczelda",
            &[],
            &NoQuestions,
            &launcher,
        )
        .await
        .unwrap();
    assert_eq!(r.uploaded.game, "01-gz2e-gczelda");

    // history, restore and resolve map a disc key with the same rule.
    let err = |r: Result<lemusync_api::HistoryReport, lemusync_engine::EngineError>| match r {
        Err(lemusync_engine::EngineError::Usage(d)) => d,
        other => panic!("{other:?}"),
    };
    assert_eq!(
        err(pc.engine.history("Ana", "dolphin", "01-gz2e").await),
        "game_many_saves:01-gz2e-gczelda, 01-gz2e-gczelda2"
    );
    assert_eq!(
        err(pc.engine.history("Ana", "dolphin", "01-gale").await),
        "game_no_save:dolphin/01-gale"
    );
    let by_stream = pc
        .engine
        .history("Ana", "dolphin", "01-gz2e-gczelda2")
        .await
        .unwrap();
    assert_ne!(by_stream.versions, Vec::new());
    assert!(matches!(
        pc.engine.restore("Ana", "dolphin", "01-gz2e", "x").await,
        Err(lemusync_engine::EngineError::Usage(d)) if d.starts_with("game_many_saves:")
    ));
}

#[tokio::test]
async fn a_disc_key_with_one_save_names_it_in_history() {
    let root = tempfile::tempdir().unwrap();
    let mut pc = Pc::new(root.path(), true);
    let roms = root.path().join("ROMS");
    rvz(&roms.join("tp.rvz"), b"GZ2E01", TP);
    pc.list_games(&roms);
    pc.engine
        .backend_add_fs(&root.path().join("remote"))
        .unwrap();
    pc.engine.init("pass phrase").await.unwrap();
    pc.engine.players_add("Ana").await.unwrap();
    pc.engine
        .accounts_map("Ana", "dolphin", "main", MapChoice::Ask)
        .await
        .unwrap();
    pc.sync().await;
    let by_disc = pc
        .engine
        .history("Ana", "dolphin", "01-gz2e")
        .await
        .unwrap();
    let by_stream = pc
        .engine
        .history("Ana", "dolphin", "01-gz2e-gczelda2")
        .await
        .unwrap();
    assert_eq!(by_disc.versions.len(), 1);
    assert_eq!(by_disc.versions[0].id, by_stream.versions[0].id);
    assert_eq!(by_disc.name.as_deref(), Some(TP));
}
