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

/// Records the argv and the lease files on the remote at launch, writes `writes` while the
/// "emulator" runs, then exits 0. `fail` refuses to start.
#[derive(Default)]
struct Writer {
    writes: Vec<(PathBuf, Vec<u8>)>,
    remote: Option<PathBuf>,
    fail: bool,
    argv: std::sync::Mutex<Vec<std::ffi::OsString>>,
    locks_at_launch: std::sync::Mutex<Option<usize>>,
}

impl Writer {
    fn writing(writes: &[(PathBuf, &[u8])], remote: &Path) -> Self {
        Self {
            writes: writes
                .iter()
                .map(|(p, c)| (p.clone(), c.to_vec()))
                .collect(),
            remote: Some(remote.to_path_buf()),
            ..Self::default()
        }
    }

    fn launched(&self) -> bool {
        !self.argv.lock().unwrap().is_empty()
    }
}

struct Writes(Vec<(PathBuf, Vec<u8>)>);

impl lemusync_engine::Child for Writes {
    fn wait(&mut self) -> std::io::Result<i32> {
        for (p, c) in &self.0 {
            std::fs::write(p, c)?;
        }
        Ok(0)
    }
}

impl lemusync_engine::Launcher for Writer {
    fn spawn(
        &self,
        argv: &[std::ffi::OsString],
    ) -> std::io::Result<Box<dyn lemusync_engine::Child>> {
        if self.fail {
            return Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "no dolphin",
            ));
        }
        *self.argv.lock().unwrap() = argv.to_vec();
        *self.locks_at_launch.lock().unwrap() = self.remote.as_deref().map(lock_files);
        Ok(Box::new(Writes(self.writes.clone())))
    }
}

/// Lease files on the remote, every stream and device.
fn lock_files(remote: &Path) -> usize {
    std::fs::read_dir(remote.join("lemusync/locks")).map_or(0, |d| {
        d.flatten()
            .map(|s| std::fs::read_dir(s.path()).map_or(0, Iterator::count))
            .sum()
    })
}

/// Answers a held lease with `choice` (`None` refuses, as the CLI without a terminal does),
/// deleting `unlock` first (the holder releasing). Never sees a conflict.
struct Answer {
    choice: Option<lemusync_engine::LeaseChoice>,
    unlock: Option<PathBuf>,
    asked: std::sync::atomic::AtomicU32,
}

impl Answer {
    fn new(choice: Option<lemusync_engine::LeaseChoice>) -> Self {
        Self {
            choice,
            unlock: None,
            asked: std::sync::atomic::AtomicU32::new(0),
        }
    }

    fn asked(&self) -> u32 {
        self.asked.load(std::sync::atomic::Ordering::SeqCst)
    }
}

impl lemusync_engine::PlayPrompt for Answer {
    fn lease_held(
        &self,
        by: &str,
        _ago: u64,
        _stale: bool,
    ) -> Result<lemusync_engine::LeaseChoice, lemusync_engine::EngineError> {
        self.asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if let Some(p) = &self.unlock {
            let _ = std::fs::remove_file(p);
        }
        self.choice
            .ok_or_else(|| lemusync_engine::EngineError::LeaseHeld(by.to_owned()))
    }

    fn conflict(
        &self,
        _c: &lemusync_api::ConflictInfo,
    ) -> Result<Option<lemusync_engine::VersionId>, lemusync_engine::EngineError> {
        panic!("no conflict")
    }
}

/// `(stream, action)` of each report, in order.
fn games_of(list: &[lemusync_api::StreamReport]) -> Vec<(&str, StreamAction)> {
    list.iter().map(|s| (s.game.as_str(), s.action)).collect()
}

/// A Flatpak Dolphin PC with the fixture's two saves, Twilight Princess and Melee installed,
/// player Ana mapped and synced to `remote`, short play timings.
async fn dolphin_player(root: &Path, remote: &Path) -> Pc {
    let mut pc = Pc::new(root, true);
    let roms = root.join("ROMS");
    rvz(&roms.join("tp.rvz"), b"GZ2E01", TP);
    rvz(&roms.join("melee.rvz"), b"GALE01", "Melee");
    pc.list_games(&roms);
    pc.engine.backend_add_fs(remote).unwrap();
    pc.engine.init("pass phrase").await.unwrap();
    pc.engine.players_add("Ana").await.unwrap();
    pc.engine
        .accounts_map("Ana", "dolphin", "main", MapChoice::Ask)
        .await
        .unwrap();
    pc.sync().await;
    let short = std::time::Duration::from_millis(20);
    pc.engine.set_play_timings(short, short, short);
    pc
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // one game through 0, 1 and 2 saves, in order
async fn play_covers_every_save_of_the_game_and_picks_up_new_ones_d59() {
    let root = tempfile::tempdir().unwrap();
    let remote = root.path().join("remote");
    let mut pc = dolphin_player(&root.path().join("pc"), &remote).await;
    let nobody = Answer::new(None);

    // One save: the disc key and the stream key both reach it.
    for query in ["01-gz2e", "01-GZ2E-gczelda2"] {
        let launcher = Writer::default();
        let r = pc
            .engine
            .play("Ana", "dolphin", query, &[], &nobody, &launcher)
            .await
            .unwrap();
        assert_eq!(r.exit_code, 0);
        assert_eq!(r.uploaded.game, "01-gz2e-gczelda2", "{query}");
        assert_eq!(
            games_of(&r.uploaded_streams),
            [("01-gz2e-gczelda2", StreamAction::Nothing)]
        );
        assert_eq!(launcher.argv.lock().unwrap()[2], FLATPAK_ID);
    }

    // No save yet: Melee launches, and the file it writes becomes the game's stream.
    let melee = pc.card().join("01-GALE-melee.gci");
    let launcher = Writer::writing(&[(melee, b"melee: first save")], &remote);
    let r = pc
        .engine
        .play("Ana", "dolphin", "01-gale", &[], &nobody, &launcher)
        .await
        .unwrap();
    assert!(launcher.launched());
    assert_eq!(*launcher.locks_at_launch.lock().unwrap(), Some(0));
    assert_eq!(r.pulled_streams, vec![]);
    assert_eq!(
        games_of(&r.uploaded_streams),
        [("01-gale-melee", StreamAction::Upload)]
    );
    assert_eq!(
        r.uploaded, r.uploaded_streams[0],
        "one stream: its own report"
    );
    assert_eq!(
        r.pulled.game, "01-gale",
        "none: a summary named after the game"
    );
    let status = pc.engine.status().await.unwrap();
    assert!(status.streams.iter().any(|s| s.game == "01-gale-melee"));

    // Two saves: both pulled and leased, one launch; a file new during play is uploaded too;
    // another game's file changed meanwhile is left to the next sync.
    std::fs::write(pc.card().join("01-GZ2E-gczelda.gci"), b"second file").unwrap();
    pc.sync().await;
    let card = pc.card();
    let launcher = Writer::writing(
        &[
            (card.join("01-GZ2E-gczelda.gci"), b"second file, played"),
            (card.join("01-GZ2E-gczelda2.gci"), b"first file, played"),
            (card.join("01-GZ2E-gczelda3.gci"), b"made while playing"),
            (card.join(SONIC), b"not this game"),
        ],
        &remote,
    );
    let r = pc
        .engine
        .play("Ana", "dolphin", "01-gz2e", &[], &nobody, &launcher)
        .await
        .unwrap();
    assert_eq!(
        *launcher.locks_at_launch.lock().unwrap(),
        Some(2),
        "every lease taken before launch"
    );
    assert_eq!(
        games_of(&r.pulled_streams),
        [
            ("01-gz2e-gczelda", StreamAction::Nothing),
            ("01-gz2e-gczelda2", StreamAction::Nothing),
        ]
    );
    assert_eq!(
        games_of(&r.uploaded_streams),
        [
            ("01-gz2e-gczelda", StreamAction::Upload),
            ("01-gz2e-gczelda2", StreamAction::Upload),
            ("01-gz2e-gczelda3", StreamAction::Upload),
        ]
    );
    assert_eq!(r.uploaded.game, "01-gz2e");
    assert_eq!(r.uploaded.files, 3, "the summary adds the streams up");
    assert_eq!(r.lease, lemusync_api::PlayLease::Held);
    assert_eq!(lock_files(&remote), 0, "every lease released");
    let again = pc.sync().await;
    assert_eq!(
        actions(&again)
            .into_iter()
            .filter(|(_, a)| *a != StreamAction::Nothing)
            .collect::<Vec<_>>(),
        [("8p-gsae-sonicadv".to_owned(), StreamAction::Upload)]
    );

    // A launch error releases every lease.
    let failing = Writer {
        fail: true,
        ..Writer::default()
    };
    let e = pc
        .engine
        .play("Ana", "dolphin", "01-gz2e", &[], &nobody, &failing)
        .await;
    assert!(
        matches!(e, Err(lemusync_engine::EngineError::Io(_))),
        "{e:?}"
    );
    assert_eq!(lock_files(&remote), 0);

    // A save stream key still plays just that save.
    let launcher = Writer::writing(
        &[(card.join("01-GZ2E-gczelda.gci"), b"only this one")],
        &remote,
    );
    let r = pc
        .engine
        .play("Ana", "dolphin", "01-GZ2E-gczelda", &[], &nobody, &launcher)
        .await
        .unwrap();
    assert_eq!(*launcher.locks_at_launch.lock().unwrap(), Some(1));
    assert_eq!(
        games_of(&r.uploaded_streams),
        [("01-gz2e-gczelda", StreamAction::Upload)]
    );
}

#[tokio::test]
async fn a_held_lease_on_one_of_two_saves_asks_once_and_a_refusal_keeps_no_lease_d59() {
    let root = tempfile::tempdir().unwrap();
    let remote = root.path().join("remote");
    let mut a = dolphin_player(&root.path().join("a"), &remote).await;
    std::fs::write(a.card().join("01-GZ2E-gczelda.gci"), b"second file").unwrap();
    a.sync().await;
    let mut b = Pc::new(&root.path().join("b"), false);
    std::fs::create_dir_all(b.app.join("config/dolphin-emu")).unwrap();
    let roms = root.path().join("b/ROMS");
    rvz(&roms.join("tp.rvz"), b"GZ2E01", TP);
    b.list_games(&roms);
    b.engine.backend_add_fs(&remote).unwrap();
    b.engine
        .join(JoinSecret::Passphrase("pass phrase".into()))
        .await
        .unwrap();
    b.engine
        .accounts_map("Ana", "dolphin", "main", MapChoice::Ask)
        .await
        .unwrap();
    b.sync().await;
    let short = std::time::Duration::from_millis(20);
    b.engine.set_play_timings(short, short, short);

    // A holds the lease of one of the two saves.
    let (stream, player) = a
        .engine
        .stream_for("Ana", "dolphin", "01-gz2e-gczelda")
        .await
        .unwrap();
    let (got, _) = a.engine.lease_acquire(stream, player, false).await.unwrap();
    assert!(matches!(got, lemusync_engine::Acquire::Ours(_)));
    let a_lock = remote
        .join("lemusync/locks")
        .join(stream.to_string())
        .join(a.engine.device_id().to_string().to_lowercase());
    assert!(a_lock.exists());

    // Refused: nothing launches and B keeps no lease.
    let refuse = Answer::new(None);
    let launcher = Writer::writing(&[], &remote);
    let e = b
        .engine
        .play("Ana", "dolphin", "01-gz2e", &[], &refuse, &launcher)
        .await;
    assert!(
        matches!(e, Err(lemusync_engine::EngineError::LeaseHeld(_))),
        "{e:?}"
    );
    assert_eq!(refuse.asked(), 1);
    assert!(!launcher.launched());
    assert_eq!(lock_files(&remote), 1, "only A's lease");

    // Play anyway: asked once, B holds the free one while it plays, then releases it.
    let anyway = Answer::new(Some(lemusync_engine::LeaseChoice::PlayAnyway));
    let launcher = Writer::writing(&[], &remote);
    let r = b
        .engine
        .play("Ana", "dolphin", "01-gz2e", &[], &anyway, &launcher)
        .await
        .unwrap();
    assert_eq!(anyway.asked(), 1);
    assert_eq!(r.lease, lemusync_api::PlayLease::PlayedAnyway);
    assert_eq!(
        r.warnings
            .iter()
            .filter(|w| w.code == lemusync_api::WarningCode::PlayedWithoutLease)
            .map(|w| w.detail.as_str())
            .collect::<Vec<_>>(),
        ["01-gz2e-gczelda"],
        "one warning per save played without its lease"
    );
    assert_eq!(*launcher.locks_at_launch.lock().unwrap(), Some(2));
    assert_eq!(lock_files(&remote), 1, "only A's lease");

    // Wait: once A releases, B takes both.
    let wait = Answer {
        unlock: Some(a_lock),
        ..Answer::new(Some(lemusync_engine::LeaseChoice::Wait))
    };
    let launcher = Writer::writing(&[], &remote);
    let r = b
        .engine
        .play("Ana", "dolphin", "01-gz2e", &[], &wait, &launcher)
        .await
        .unwrap();
    assert_eq!(wait.asked(), 1);
    assert_eq!(r.lease, lemusync_api::PlayLease::Held);
    assert_eq!(*launcher.locks_at_launch.lock().unwrap(), Some(2));
    assert_eq!(lock_files(&remote), 0);
}

#[tokio::test]
async fn one_failed_upload_keeps_the_report_and_the_other_save_d59() {
    let root = tempfile::tempdir().unwrap();
    let remote = root.path().join("remote");
    let mut pc = dolphin_player(&root.path().join("pc"), &remote).await;
    std::fs::write(pc.card().join("01-GZ2E-gczelda.gci"), b"second file").unwrap();
    pc.sync().await;
    let card = pc.card();
    let launcher = Writer::writing(
        &[
            (card.join("01-GZ2E-gczelda.gci"), b"second file, played"),
            (card.join("01-GZ2E-gczelda2.gci"), b"first file, played"),
        ],
        &remote,
    );
    // The first upload after exit (streams go in order: gczelda first) fails once.
    pc.engine.arm_failpoint("upload.before_manifest");
    let r = pc
        .engine
        .play(
            "Ana",
            "dolphin",
            "01-gz2e",
            &[],
            &Answer::new(None),
            &launcher,
        )
        .await
        .unwrap();
    let done: Vec<_> = r
        .uploaded_streams
        .iter()
        .map(|s| (s.game.as_str(), s.action, s.done))
        .collect();
    assert_eq!(
        done,
        [
            ("01-gz2e-gczelda", StreamAction::Nothing, false),
            ("01-gz2e-gczelda2", StreamAction::Upload, true),
        ]
    );
    assert!(!r.uploaded.done, "the summary shows one isn't done");
    let failed: Vec<_> = r
        .warnings
        .iter()
        .filter(|w| w.code == lemusync_api::WarningCode::UploadFailed)
        .map(|w| w.detail.as_str())
        .collect();
    assert_eq!(failed, ["01-gz2e-gczelda: injected"]);
    assert_eq!(lock_files(&remote), 0, "every lease released");
    // The failed save kept its files and base: the next sync uploads it.
    let again = pc.sync().await;
    assert!(
        actions(&again).contains(&("01-gz2e-gczelda".to_owned(), StreamAction::Upload)),
        "{:?}",
        actions(&again)
    );
}

#[tokio::test]
async fn history_and_restore_still_need_one_save_of_the_game() {
    let root = tempfile::tempdir().unwrap();
    let mut pc = dolphin_player(root.path(), &root.path().join("remote")).await;
    std::fs::write(pc.card().join("01-GZ2E-gczelda.gci"), b"second file").unwrap();
    pc.sync().await;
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
