//! Linux tests of the Android host: temp dirs, in-memory secrets, a fake emulator folder.
#![allow(clippy::unwrap_used, clippy::panic)] // tests: a failure here is a failed test

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use lemusync_api::{JoinWire, MapChoiceWire, Response, Secret};
use lemusync_engine::MemorySecrets;
use lemusync_host::{Entry, FakeTree};
use tempfile::TempDir;
use zeroize::Zeroizing;

use super::*;
use crate::link::Link;
use crate::link::calls::{connect, exchange};

const SAVE: &str = "GC/USA/Card A/01-GZ2E-gczelda2.gci";
const KDF: KdfParams = KdfParams {
    m_kib: 19_456,
    t: 1,
    p: 1,
};

/// A folder that counts how it is used.
#[derive(Default)]
struct Spy {
    inner: FakeTree,
    reads: AtomicUsize,
    writes: AtomicUsize,
}

impl TreeFs for Spy {
    fn list(&self, rel: &str) -> std::io::Result<Vec<Entry>> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        self.inner.list(rel)
    }
    fn read(&self, rel: &str) -> std::io::Result<Vec<u8>> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        self.inner.read(rel)
    }
    fn write_new(&self, rel: &str, bytes: &[u8]) -> std::io::Result<()> {
        self.writes.fetch_add(1, Ordering::SeqCst);
        self.inner.write_new(rel, bytes)
    }
    fn replace(&self, tmp: &str, target: &str) -> std::io::Result<()> {
        self.writes.fetch_add(1, Ordering::SeqCst);
        self.inner.replace(tmp, target)
    }
    fn delete(&self, rel: &str) -> std::io::Result<()> {
        self.writes.fetch_add(1, Ordering::SeqCst);
        self.inner.delete(rel)
    }
}

fn start(dir: &TempDir, trees: Vec<(String, Arc<dyn TreeFs>)>) -> Host {
    Host::start(
        &dir.path().join("files"),
        Arc::new(MemorySecrets::default()),
        trees,
        KDF,
    )
    .unwrap()
}

async fn call(host: &Host, request: Request) -> Response {
    let link = Link::at(host.socket().to_owned());
    let mut client = connect(&link).await.ok().unwrap();
    match exchange(&mut client, request, Duration::from_secs(60)).await {
        Ok(r) => r,
        Err(e) => panic!("call failed: {:?}", e.into_state()),
    }
}

fn spy_with_save(bytes: &[u8]) -> Arc<Spy> {
    let spy = Arc::new(Spy::default());
    spy.inner.put(SAVE, bytes, 1_000);
    spy
}

fn secret(s: &str) -> Secret {
    Secret::new(Zeroizing::new(s.to_owned()))
}

fn ok(r: &Response) {
    assert!(!matches!(r, Response::Error(_)), "{r:?}");
}

/// A repo on a local folder with player "ana" mapped to Dolphin's implicit account.
async fn set_up_repo(host: &Host, dir: &TempDir) {
    let remote = dir.path().join("remote");
    std::fs::create_dir_all(&remote).unwrap();
    let path = remote.to_string_lossy().into_owned();
    ok(&call(host, Request::BackendAddFs { path }).await);
    let passphrase = secret("correct horse battery");
    ok(&call(host, Request::Init { passphrase }).await);
    ok(&call(host, Request::PlayersAdd { name: "ana".into() }).await);
    ok(&call(
        host,
        Request::AccountsMap {
            player: "ana".into(),
            emulator: "dolphin".into(),
            account: "main".into(),
            choice: MapChoiceWire::Keep,
        },
    )
    .await);
    ok(&call(host, Request::ConfirmFirstSync).await);
}

#[tokio::test]
async fn status_answers_on_the_hosted_socket() {
    let dir = TempDir::new().unwrap();
    let host = start(&dir, Vec::new());
    assert!(matches!(
        call(&host, Request::Status).await,
        Response::Status(_)
    ));
}

#[tokio::test]
async fn add_tree_makes_dolphin_visible_to_scan() {
    let dir = TempDir::new().unwrap();
    let host = start(&dir, Vec::new());
    host.add_tree("dolphin", spy_with_save(b"zelda"))
        .await
        .unwrap();
    let Response::Scan(report) = call(&host, Request::Scan).await else {
        panic!("not a scan")
    };
    let dolphin = report
        .installs
        .iter()
        .find(|i| i.emulator == "dolphin")
        .unwrap();
    assert!(dolphin.granted, "the mirror folder is granted");
    assert!(dolphin.accounts.iter().any(|a| a.id == "main"));
}

#[tokio::test]
async fn join_maps_dolphin_and_restores_into_an_empty_card_folder() {
    let source = TempDir::new().unwrap();
    let pc = start(&source, Vec::new());
    pc.add_tree("dolphin", spy_with_save(b"zelda"))
        .await
        .unwrap();
    set_up_repo(&pc, &source).await;
    ok(&call(&pc, Request::Sync { dry_run: false }).await);

    let target = TempDir::new().unwrap();
    let phone = start(&target, Vec::new());
    let tree = Arc::new(FakeTree::new());
    tree.put_dir("GC/USA/Card A");
    phone.add_tree("dolphin", tree.clone()).await.unwrap();
    let path = source.path().join("remote").to_string_lossy().into_owned();
    ok(&call(&phone, Request::BackendAddFs { path }).await);
    ok(&call(
        &phone,
        Request::Join {
            secret: JoinWire::Passphrase(secret("correct horse battery")),
        },
    )
    .await);
    ok(&call(
        &phone,
        Request::AccountsMap {
            player: "ana".into(),
            emulator: "dolphin".into(),
            account: "main".into(),
            choice: MapChoiceWire::Ask,
        },
    )
    .await);
    ok(&call(&phone, Request::ConfirmFirstSync).await);
    ok(&call(&phone, Request::Sync { dry_run: false }).await);
    assert_eq!(phone.pending().await.unwrap(), 1);
    assert_eq!(tree.get(SAVE), None);
    assert_eq!(phone.apply().await.unwrap().applied, 1);
    assert_eq!(tree.get(SAVE).as_deref(), Some(b"zelda".as_slice()));
}

#[tokio::test]
async fn an_unknown_emulator_is_a_config_error() {
    let dir = TempDir::new().unwrap();
    let host = start(&dir, Vec::new());
    let err = host
        .add_tree("nope", spy_with_save(b"x"))
        .await
        .unwrap_err();
    assert_eq!(err, HostError::Config);
}

#[tokio::test]
async fn a_sync_pulls_first_and_never_writes_the_folder() {
    let dir = TempDir::new().unwrap();
    let spy = spy_with_save(b"zelda v1");
    let host = start(&dir, Vec::new());
    host.add_tree("dolphin", spy.clone()).await.unwrap();
    set_up_repo(&host, &dir).await;
    let before = spy.reads.load(Ordering::SeqCst);
    let Response::Sync(report) = call(&host, Request::Sync { dry_run: false }).await else {
        panic!("not a sync")
    };
    assert_eq!(report.streams.len(), 1);
    assert!(spy.reads.load(Ordering::SeqCst) > before, "pulled first");
    assert_eq!(
        spy.writes.load(Ordering::SeqCst),
        0,
        "a sync never writes the folder"
    );
}

#[tokio::test]
async fn pending_and_apply_follow_a_change_in_the_mirror() {
    let dir = TempDir::new().unwrap();
    let spy = spy_with_save(b"zelda v1");
    let host = start(&dir, Vec::new());
    host.add_tree("dolphin", spy.clone()).await.unwrap();
    set_up_repo(&host, &dir).await;
    call(&host, Request::Sync { dry_run: false }).await;
    assert_eq!(host.pending().await.unwrap(), 0);
    // What a restore does: the engine rewrites the file in the mirror.
    let mirrored = dir.path().join("files/trees/dolphin").join(SAVE);
    std::fs::write(&mirrored, b"zelda v2").unwrap();
    assert_eq!(host.pending().await.unwrap(), 1);
    let report = host.apply().await.unwrap();
    assert_eq!(report.applied, 1);
    assert_eq!(spy.inner.get(SAVE).unwrap(), b"zelda v2");
    assert_eq!(host.pending().await.unwrap(), 0);
}

/// D63's claim: when Apply keeps the emulator's bytes over a newer engine version, the engine
/// version is still in the remote history.
#[tokio::test]
async fn the_version_apply_replaced_is_still_in_history() {
    let dir = TempDir::new().unwrap();
    let spy = spy_with_save(b"zelda v1");
    let host = start(&dir, Vec::new());
    host.add_tree("dolphin", spy.clone()).await.unwrap();
    set_up_repo(&host, &dir).await;
    call(&host, Request::Sync { dry_run: false }).await;
    // The engine's newer version lands in the mirror and is uploaded.
    let mirrored = dir.path().join("files/trees/dolphin").join(SAVE);
    std::fs::write(&mirrored, b"zelda engine").unwrap();
    let Response::Sync(report) = call(&host, Request::Sync { dry_run: false }).await else {
        panic!("not a sync")
    };
    let game = report.streams[0].game.clone();
    // Dolphin saved meanwhile.
    spy.inner.put(SAVE, b"zelda dolphin", 9_000);
    let applied = host.apply().await.unwrap();
    assert_eq!(applied.kept_emulator, 1, "{applied:?}");
    assert_eq!(spy.inner.get(SAVE).unwrap(), b"zelda dolphin");
    let Response::History(history) = call(
        &host,
        Request::History {
            game,
            emu: Some("dolphin".into()),
            player: None,
        },
    )
    .await
    else {
        panic!("not a history")
    };
    assert!(
        history.versions.len() >= 2,
        "both the first and the engine version are listed: {history:?}"
    );
}

#[test]
fn start_global_is_idempotent_and_publishes_the_socket() {
    use crate::native::ForeignError;
    struct NoSecrets;
    impl ForeignSecrets for NoSecrets {
        fn get(&self, _: String) -> Result<Option<String>, ForeignError> {
            Ok(None)
        }
        fn set(&self, _: String, _: String) -> Result<(), ForeignError> {
            Ok(())
        }
        fn delete(&self, _: String) -> Result<(), ForeignError> {
            Ok(())
        }
    }
    let dir = TempDir::new().unwrap();
    let files = dir.path().join("files");
    let files = files.to_str().unwrap();
    start_global(files, Arc::new(NoSecrets), HashMap::new(), KDF).unwrap();
    let socket = Link::default_socket().path.unwrap();
    assert_eq!(socket, dir.path().join("files/run/daemon.sock"));
    // A second start, even with another folder, changes nothing.
    start_global("/nonexistent", Arc::new(NoSecrets), HashMap::new(), KDF).unwrap();
    assert_eq!(Link::default_socket().path.unwrap(), socket);
    let rt = tokio::runtime::Runtime::new().unwrap();
    let state = rt.block_on(async {
        let link = Link::default_socket();
        let mut client = connect(&link).await.ok().unwrap();
        exchange(&mut client, Request::Status, Duration::from_secs(30))
            .await
            .ok()
            .unwrap()
    });
    assert!(matches!(state, Response::Status(_)));
}

#[test]
fn a_second_engine_on_the_same_files_is_engine_locked() {
    let dir = TempDir::new().unwrap();
    let _first = start(&dir, Vec::new());
    let second = Host::start(
        &dir.path().join("files"),
        Arc::new(MemorySecrets::default()),
        Vec::new(),
        KDF,
    );
    assert!(matches!(second, Err(HostError::EngineLocked)));
}

#[test]
fn a_relative_files_dir_is_refused() {
    let r = Host::start(
        Path::new("files"),
        Arc::new(MemorySecrets::default()),
        Vec::new(),
        KDF,
    );
    assert!(matches!(r, Err(HostError::Config)));
}
