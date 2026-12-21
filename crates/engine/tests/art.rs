//! Game art: the plan, the cache, downloads through a fake fetcher, custom images (D71-D73).
//! Temp dirs only, no network.
#![allow(clippy::unwrap_used)] // tests: a failure here is a failed test

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use common::env;
use lemusync_core::art::Orientation;
use lemusync_engine::Engine;
use lemusync_engine::art::{
    ArtCode, ArtError, ArtFetcher, ArtGamePlan, FetchFuture, FetchMode, art_path_for,
    banner_path_for, fetch_plan, import_banner, import_custom, listing, listing_banner,
    valid_banner_choice, valid_choice,
};

const STEM: &str = "Legend of Zelda, The - Twilight Princess (USA)";
const KEY: &str = "01-gz2e";

/// The smallest header `sniff` accepts as a PNG of `w` x `h`.
fn png(w: u32, h: u32) -> Vec<u8> {
    let mut v = b"\x89PNG\r\n\x1a\n".to_vec();
    v.extend(13u32.to_be_bytes());
    v.extend(b"IHDR");
    v.extend(w.to_be_bytes());
    v.extend(h.to_be_bytes());
    v.extend([8, 2, 0, 0, 0]);
    v.extend([0; 4]);
    v.extend(0u32.to_be_bytes());
    v.extend(b"IDAT");
    v.extend([0; 4]);
    v
}

enum Reply {
    Bytes(Vec<u8>),
    NotFound,
    Network,
    TooLarge,
}

/// Serves a reply per URL, and counts the calls.
struct Fake {
    reply: Box<dyn Fn(&str) -> Reply + Send + Sync>,
    calls: Mutex<Vec<String>>,
}

impl Fake {
    fn new(reply: impl Fn(&str) -> Reply + Send + Sync + 'static) -> Self {
        Self {
            reply: Box::new(reply),
            calls: Mutex::default(),
        }
    }

    fn count(&self) -> usize {
        self.calls.lock().unwrap().len()
    }
}

impl ArtFetcher for Fake {
    fn get<'a>(&'a self, url: &'a str) -> FetchFuture<'a> {
        self.calls.lock().unwrap().push(url.to_owned());
        let reply = (self.reply)(url);
        Box::pin(async move {
            match reply {
                Reply::Bytes(b) => Ok(Some(b)),
                Reply::NotFound => Ok(None),
                Reply::Network => Err(ArtError::new(ArtCode::Network, "timeout")),
                Reply::TooLarge => Err(ArtError::new(ArtCode::TooLarge, "body")),
            }
        })
    }
}

static NOW: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
struct Slow;
impl ArtFetcher for Slow {
    fn get<'a>(&'a self, _url: &'a str) -> FetchFuture<'a> {
        Box::pin(async {
            let n = NOW.fetch_add(1, Ordering::SeqCst) + 1;
            PEAK.fetch_max(n, Ordering::SeqCst);
            tokio::time::sleep(std::time::Duration::from_millis(15)).await;
            NOW.fetch_sub(1, Ordering::SeqCst);
            Ok(None)
        })
    }
}

struct Pc {
    dir: tempfile::TempDir,
    root: PathBuf,
    engine: Engine,
}

/// A Dolphin game `01-gz2e` whose file is named like a libretro entry.
fn pc() -> Pc {
    let dir = tempfile::tempdir().unwrap();
    let rom = dir.path().join(format!("{STEM}.iso"));
    std::fs::write(&rom, b"").unwrap();
    let mut engine = Engine::open(env(dir.path())).unwrap();
    engine
        .config_set(
            &format!("emulators.dolphin.games.{KEY}"),
            &[rom.display().to_string()],
        )
        .unwrap();
    let root = engine.art_plan(None).unwrap().root;
    Pc { dir, root, engine }
}

fn set(pc: &mut Pc, key: &str, value: &str) {
    pc.engine.config_set(key, &[value.to_owned()]).unwrap();
}

fn code<T: std::fmt::Debug>(r: Result<T, lemusync_engine::EngineError>) -> String {
    r.unwrap_err().code().to_owned()
}

fn game_plan(pc: &Pc) -> ArtGamePlan {
    pc.engine
        .art_plan(Some(("dolphin".into(), KEY.into())))
        .unwrap()
        .games
        .remove(0)
}

fn cached(root: &Path, id: &str, ext: &str) -> PathBuf {
    root.join("cache")
        .join("dolphin")
        .join(KEY)
        .join(format!("{id}.{ext}"))
}

#[test]
fn the_plan_lists_candidates_with_the_stem_and_ids_and_touches_nothing() {
    let pc = pc();
    let plan = pc.engine.art_plan(None).unwrap();
    assert_eq!(plan.download, None);
    let g = &plan.games[0];
    assert_eq!((g.emulator.as_str(), g.key.as_str()), ("dolphin", KEY));
    let ids: Vec<_> = g.candidates.iter().map(|c| c.id).collect();
    assert_eq!(
        ids,
        [
            "libretro-title",
            "libretro-snap",
            "libretro-boxart",
            "gametdb-cover",
            "gametdb-coverfull"
        ]
    );
    assert!(g.candidates[0].urls[0].contains("Twilight%20Princess"));
    assert!(g.candidates[3].urls[0].ends_with("/GZ2E01.png"));
    assert!(!plan.root.exists(), "no write, no directory");
}

#[tokio::test]
async fn fetching_refuses_until_the_user_turned_downloads_on() {
    let mut pc = pc();
    let fake = Fake::new(|_| Reply::NotFound);
    let plan = pc.engine.art_plan(None).unwrap();
    let e = fetch_plan(&plan, &fake, FetchMode::AutomaticOnly).await;
    assert_eq!(code(e), "art_download_off");
    set(&mut pc, "art.download", "false");
    let plan = pc.engine.art_plan(None).unwrap();
    assert_eq!(plan.download, Some(false));
    let e = fetch_plan(&plan, &fake, FetchMode::All).await;
    assert_eq!(code(e), "art_download_off");
    assert_eq!(fake.count(), 0);
}

#[tokio::test]
async fn the_first_available_candidate_wins_and_shows_in_the_games_report() {
    let mut pc = pc();
    set(&mut pc, "art.download", "true");
    let fake = Fake::new(|url| {
        if url.contains("Named_Snaps") {
            Reply::Bytes(png(512, 384))
        } else {
            Reply::NotFound
        }
    });
    let plan = pc.engine.art_plan(None).unwrap();
    let report = fetch_plan(&plan, &fake, FetchMode::AutomaticOnly)
        .await
        .unwrap();
    assert_eq!(
        report
            .fetched
            .iter()
            .map(|r| r.candidate.as_str())
            .collect::<Vec<_>>(),
        ["libretro-snap"]
    );
    assert_eq!(report.missing.len(), 1, "the title screen was a 404");
    assert_eq!(report.failed, []);
    assert!(cached(&pc.root, "libretro-snap", "png").is_file());
    assert!(cached(&pc.root, "libretro-title", "miss").is_file());
    assert!(
        !fake
            .calls
            .lock()
            .unwrap()
            .iter()
            .any(|u| u.contains("Named_Boxarts")),
        "it stops at the first hit"
    );
    let info = pc.engine.games_report().unwrap().games.remove(0);
    assert_eq!(
        info.art.as_deref(),
        Some(cached(&pc.root, "libretro-snap", "png").to_str().unwrap())
    );
}

#[tokio::test]
async fn misses_are_remembered_and_network_errors_are_not() {
    let mut pc = pc();
    set(&mut pc, "art.download", "true");
    let plan = pc.engine.art_plan(None).unwrap();

    let net = Fake::new(|_| Reply::Network);
    let report = fetch_plan(&plan, &net, FetchMode::All).await.unwrap();
    assert!(report.fetched.is_empty() && report.missing.is_empty());
    assert_eq!(report.failed.len(), 5);
    assert!(
        !pc.root.join("cache").exists(),
        "a network error writes nothing"
    );
    let first = net.count();
    fetch_plan(&plan, &net, FetchMode::All).await.unwrap();
    assert_eq!(net.count(), 2 * first, "and is retried");

    let gone = Fake::new(|_| Reply::NotFound);
    let report = fetch_plan(&plan, &gone, FetchMode::All).await.unwrap();
    assert_eq!(report.missing.len(), 5);
    assert!(cached(&pc.root, "gametdb-coverfull", "miss").is_file());
    let calls = gone.count();
    assert!(calls >= 5);
    let again = fetch_plan(&plan, &gone, FetchMode::All).await.unwrap();
    assert_eq!(gone.count(), calls, "a fresh miss makes no request");
    assert!(again.fetched.is_empty() && again.failed.is_empty());

    // Older than 7 days: tried again.
    let marker = cached(&pc.root, "gametdb-cover", "miss");
    let old = std::time::SystemTime::now() - std::time::Duration::from_hours(192);
    std::fs::File::options()
        .write(true)
        .open(&marker)
        .unwrap()
        .set_modified(old)
        .unwrap();
    fetch_plan(&plan, &gone, FetchMode::All).await.unwrap();
    assert_eq!(gone.count(), calls + 2, "the cover candidate has two URLs");
}

#[tokio::test]
async fn bad_bytes_are_never_cached() {
    let mut pc = pc();
    set(&mut pc, "art.download", "true");
    let plan = pc.engine.art_plan(None).unwrap();
    let replies: [fn(&str) -> Reply; 3] = [
        |_| Reply::Bytes(b"<html>nope</html>".to_vec()),
        |_| Reply::Bytes(vec![0x89; 9 * 1024 * 1024]),
        |_| Reply::TooLarge,
    ];
    for reply in replies {
        let fake = Fake::new(reply);
        let report = fetch_plan(&plan, &fake, FetchMode::All).await.unwrap();
        assert_eq!(report.fetched, []);
        for id in ["libretro-title", "gametdb-cover"] {
            for ext in ["png", "jpg", "webp"] {
                assert!(!cached(&pc.root, id, ext).exists());
            }
        }
        assert!(cached(&pc.root, "libretro-title", "miss").is_file());
        std::fs::remove_dir_all(pc.root.join("cache")).unwrap();
    }
}

#[tokio::test]
async fn at_most_two_downloads_run_at_once() {
    let mut pc = pc();
    set(&mut pc, "art.download", "true");
    let mut plan = pc.engine.art_plan(None).unwrap();
    let template = plan.games[0].clone();
    plan.games = (0..6)
        .map(|i| ArtGamePlan {
            key: format!("0{i}-gz2e"),
            ..template.clone()
        })
        .collect();
    fetch_plan(&plan, &Slow, FetchMode::AutomaticOnly)
        .await
        .unwrap();
    assert_eq!(PEAK.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn a_plan_naming_a_bad_game_fetches_nothing_for_it() {
    let mut pc = pc();
    set(&mut pc, "art.download", "true");
    let mut plan = pc.engine.art_plan(None).unwrap();
    plan.games[0].key = "../x".into();
    let mut other = plan.games[0].clone();
    other.emulator = "nope".into();
    other.key = KEY.into();
    plan.games.push(other);
    let fake = Fake::new(|_| Reply::Bytes(png(10, 10)));
    let report = fetch_plan(&plan, &fake, FetchMode::All).await.unwrap();
    assert_eq!(fake.count(), 0);
    assert_eq!(report.failed.len(), 2);
    assert!(report.failed.iter().all(|f| f.code == ArtCode::BadGame));
    assert!(!pc.root.exists());
}

#[tokio::test]
async fn a_disk_error_is_a_failure_in_the_report_not_an_abort() {
    let mut pc = pc();
    set(&mut pc, "art.download", "true");
    let mut plan = pc.engine.art_plan(None).unwrap();
    let blocker = pc.root.parent().unwrap().join("blocker");
    std::fs::write(&blocker, b"x").unwrap();
    plan.root = blocker.join("sub");
    let fake = Fake::new(|_| Reply::Bytes(png(10, 10)));
    let report = fetch_plan(&plan, &fake, FetchMode::All).await.unwrap();
    assert_eq!(report.fetched.len(), 0);
    assert_eq!(report.failed.len(), 5);
    assert!(report.failed.iter().all(|f| f.code == ArtCode::Io));
}

#[test]
fn bad_games_are_refused_before_any_path_is_built() {
    let pc = pc();
    for (emulator, key) in [
        ("nope", KEY),
        ("dolphin", "../x"),
        ("dolphin", "a/b"),
        ("dolphin", ""),
        ("dolphin", "not-in-the-catalog"),
        ("../dolphin", KEY),
    ] {
        let e = pc.engine.art_plan(Some((emulator.into(), key.into())));
        assert_eq!(code(e), "art_bad_game", "{emulator} {key}");
    }
    assert_eq!(art_path_for(&pc.root, "dolphin", "../x", None), None);
    assert_eq!(art_path_for(&pc.root, "nope", KEY, None), None);
    let src = pc.root.join("x.png");
    assert_eq!(
        code(import_custom(&pc.root, "dolphin", "a/b", &src)),
        "art_bad_game"
    );
    assert!(!pc.root.exists());
}

#[test]
fn custom_import_checks_the_file_it_opens() {
    let pc = pc();
    let tmp = tempfile::tempdir().unwrap();
    let t = tmp.path();
    let good = t.join("mine.png");
    std::fs::write(&good, png(1280, 720)).unwrap();
    let import = |p: &Path| import_custom(&pc.root, "dolphin", KEY, p);

    let text = t.join("a.png");
    std::fs::write(&text, b"hello, not an image").unwrap();
    assert_eq!(code(import(&text)), "art_bad_image");
    let big = t.join("big.png");
    let mut bytes = png(10, 10);
    bytes.resize(9 * 1024 * 1024, 0);
    std::fs::write(&big, bytes).unwrap();
    assert_eq!(code(import(&big)), "art_too_large");
    assert_eq!(code(import(t)), "art_bad_image", "a directory");
    assert_eq!(code(import(&t.join("missing.png"))), "art_not_found");
    #[cfg(unix)]
    {
        let link = t.join("link.png");
        std::os::unix::fs::symlink(&good, &link).unwrap();
        assert_eq!(code(import(&link)), "art_bad_image", "a symlink");
    }
    assert!(!pc.root.join("custom").exists(), "nothing written so far");

    let dest = import(&good).unwrap();
    assert_eq!(
        dest,
        pc.root
            .join("custom")
            .join("dolphin")
            .join(format!("{KEY}.png"))
    );
    assert!(dest.is_file());
    assert_eq!(
        art_path_for(&pc.root, "dolphin", KEY, Some("custom")),
        Some(dest.clone())
    );
    // A JPEG replaces it and the old extension is removed.
    let mut jpg = vec![0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x11, 0x08];
    jpg.extend(720u16.to_be_bytes());
    jpg.extend(1280u16.to_be_bytes());
    jpg.extend([3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1]);
    let jpg_src = t.join("m.jpg");
    std::fs::write(&jpg_src, jpg).unwrap();
    let dest2 = import(&jpg_src).unwrap();
    assert_eq!(dest2.extension().unwrap(), "jpg");
    assert!(!dest.exists());
}

#[tokio::test]
async fn a_custom_choice_wins_and_the_listing_puts_horizontal_first() {
    let mut pc = pc();
    set(&mut pc, "art.download", "true");
    let fake = Fake::new(|url| {
        if url.contains("Named_Boxarts") {
            Reply::Bytes(png(300, 400))
        } else if url.contains("Named_Snaps") {
            Reply::Bytes(png(512, 384))
        } else {
            Reply::NotFound
        }
    });
    let plan = pc.engine.art_plan(None).unwrap();
    fetch_plan(&plan, &fake, FetchMode::All).await.unwrap();
    let mine = tempfile::tempdir().unwrap();
    let src = mine.path().join("m.png");
    std::fs::write(&src, png(1280, 720)).unwrap();
    let custom = import_custom(&pc.root, "dolphin", KEY, &src).unwrap();
    set(&mut pc, &format!("art.choice.dolphin.{KEY}"), "custom");

    let gp = game_plan(&pc);
    assert_eq!(gp.choice.as_deref(), Some("custom"));
    let l = listing(&pc.root, &gp);
    assert_eq!(l.selected.as_deref(), Some("custom"));
    let ids: Vec<_> = l.items.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(ids, ["custom", "libretro-snap", "libretro-boxart"]);
    assert!(
        l.items[..2]
            .iter()
            .all(|i| i.orientation == Orientation::Horizontal)
    );
    assert_eq!((l.items[1].width, l.items[1].height), (512, 384));
    assert_eq!(
        pc.engine.games_report().unwrap().games[0].art.as_deref(),
        Some(custom.to_str().unwrap())
    );
    set(
        &mut pc,
        &format!("art.choice.dolphin.{KEY}"),
        "libretro-boxart",
    );
    assert_eq!(
        pc.engine.games_report().unwrap().games[0].art.as_deref(),
        Some(cached(&pc.root, "libretro-boxart", "png").to_str().unwrap())
    );
}

#[test]
fn art_config_keys_round_trip_and_refuse_bad_values() {
    let mut pc = pc();
    let key = "art.choice.cemu.101c9400";
    assert_eq!(pc.engine.config_get(key).unwrap(), serde_json::Value::Null);
    set(&mut pc, key, "gametdb-cover");
    assert_eq!(pc.engine.config_get(key).unwrap(), "gametdb-cover");
    set(&mut pc, key, "custom");
    assert_eq!(pc.engine.config_get(key).unwrap(), "custom");
    let bad = pc.engine.config_set(key, &["bogus".into()]);
    assert_eq!(code(bad), "usage");
    assert_eq!(pc.engine.config_get(key).unwrap(), "custom");
    for k in [
        "art.choice.nope.abc",
        "art.choice.cemu.A/B",
        "art.choice.cemu",
    ] {
        assert!(pc.engine.config_set(k, &["custom".into()]).is_err(), "{k}");
    }
    pc.engine.config_unset(key).unwrap();
    assert_eq!(pc.engine.config_get(key).unwrap(), serde_json::Value::Null);

    assert_eq!(
        pc.engine.config_get("art.download").unwrap(),
        serde_json::Value::Null
    );
    set(&mut pc, "art.download", "true");
    assert_eq!(pc.engine.config_get("art.download").unwrap(), true);
    assert!(
        pc.engine
            .config_set("art.download", &["maybe".into()])
            .is_err()
    );
    pc.engine.config_unset("art.download").unwrap();
    assert_eq!(pc.engine.art_plan(None).unwrap().download, None);
}

#[test]
fn listing_games_makes_no_directory_and_no_request() {
    let pc = pc();
    let report = pc.engine.games_report().unwrap();
    assert_eq!(report.games.len(), 1);
    assert_eq!(report.games[0].art, None);
    assert!(!pc.root.exists());
}

/// Hits the real hosts. Run by hand: `cargo test -p lemusync-engine --test art -- --ignored`.
#[tokio::test]
#[ignore = "real network"]
async fn real_hosts_serve_twilight_princess() {
    let mut pc = pc();
    set(&mut pc, "art.download", "true");
    let plan = pc.engine.art_plan(None).unwrap();
    let fetcher = lemusync_engine::art::HttpFetcher::new().unwrap();
    let report = fetch_plan(&plan, &fetcher, FetchMode::All).await.unwrap();
    println!("{report:?}");
    // libretro must answer. GameTDB may time out on a slow link (its TLS handshake took
    // about 10 s over a VPN on 2026-12-20); a network failure is retried later, never a miss.
    for id in ["libretro-title", "libretro-snap", "libretro-boxart"] {
        assert!(
            report.fetched.iter().any(|r| r.candidate == id),
            "{id}: {report:?}"
        );
    }
    assert!(
        report
            .failed
            .iter()
            .all(|f| f.target.candidate.starts_with("gametdb")
                && f.code == lemusync_engine::art::ArtCode::Network),
        "{:?}",
        report.failed
    );
    let files: BTreeMap<_, _> = listing(&pc.root, &game_plan(&pc))
        .items
        .into_iter()
        .map(|i| (i.id, (i.width, i.height)))
        .collect();
    println!("{files:?}");
    assert!(files.contains_key("libretro-title") || files.contains_key("gametdb-cover"));
}

#[tokio::test]
async fn urls_off_the_allowlist_are_never_requested() {
    let mut pc = pc();
    set(&mut pc, "art.download", "true");
    let mut plan = pc.engine.art_plan(None).unwrap();
    for g in &mut plan.games {
        for c in &mut g.candidates {
            c.urls = vec![
                "http://art.gametdb.com/x.png".into(),
                "https://169.254.169.254/x.png".into(),
                "file:///etc/passwd".into(),
            ];
        }
    }
    let fake = Fake::new(|_| Reply::Bytes(png(10, 10)));
    let report = fetch_plan(&plan, &fake, FetchMode::All).await.unwrap();
    assert_eq!(fake.count(), 0);
    assert!(report.fetched.is_empty() && report.missing.is_empty());
    assert_eq!(report.failed.len(), 5);
    assert!(report.failed.iter().all(|f| f.code == ArtCode::Network));
    assert!(!pc.root.join("cache").exists(), "no .miss marker");
}

// ---- Banner (D78) ----

fn put_banner(pc: &Pc, name: &str, bytes: &[u8]) -> PathBuf {
    let dir = pc.root.join("banner").join("dolphin");
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(name);
    std::fs::write(&p, bytes).unwrap();
    p
}

fn put_cached(pc: &Pc, id: &str, w: u32, h: u32) -> PathBuf {
    let p = cached(&pc.root, id, "png");
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(&p, png(w, h)).unwrap();
    p
}

fn banner_of(pc: &Pc) -> Option<String> {
    pc.engine.games_report().unwrap().games[0].banner.clone()
}

fn art_of(pc: &Pc) -> Option<String> {
    pc.engine.games_report().unwrap().games[0].art.clone()
}

#[test]
fn an_unset_banner_follows_the_card() {
    let pc = pc();
    let card = put_cached(&pc, "libretro-title", 640, 360);
    assert_eq!(banner_of(&pc).as_deref(), card.to_str());
    assert_eq!(banner_of(&pc), art_of(&pc));
    assert_eq!(
        banner_path_for(&pc.root, "dolphin", KEY, None, None),
        Some(card)
    );
}

#[test]
fn none_hides_the_banner_but_not_the_card() {
    let mut pc = pc();
    put_cached(&pc, "libretro-title", 640, 360);
    set(&mut pc, &format!("art.banner.dolphin.{KEY}"), "none");
    assert_eq!(banner_of(&pc), None);
    assert!(art_of(&pc).is_some());
    assert_eq!(game_plan(&pc).banner_choice.as_deref(), Some("none"));
}

#[test]
fn a_candidate_banner_is_that_cached_file() {
    let mut pc = pc();
    put_cached(&pc, "libretro-title", 640, 360);
    let boxart = put_cached(&pc, "libretro-boxart", 300, 400);
    set(
        &mut pc,
        &format!("art.banner.dolphin.{KEY}"),
        "libretro-boxart",
    );
    assert_eq!(banner_of(&pc).as_deref(), boxart.to_str());
    assert_ne!(banner_of(&pc), art_of(&pc));
}

#[test]
fn a_custom_banner_is_the_banner_file_never_the_card_custom() {
    let mut pc = pc();
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("m.png");
    std::fs::write(&src, png(1280, 720)).unwrap();
    let card_custom = import_custom(&pc.root, "dolphin", KEY, &src).unwrap();
    set(&mut pc, &format!("art.choice.dolphin.{KEY}"), "custom");
    set(&mut pc, &format!("art.banner.dolphin.{KEY}"), "custom");
    // No banner file yet: nothing, not the card's custom file.
    assert_eq!(banner_of(&pc), None);
    let dest = import_banner(&pc.root, "dolphin", KEY, &src).unwrap();
    assert_eq!(
        dest,
        pc.root
            .join("banner")
            .join("dolphin")
            .join(format!("{KEY}.png"))
    );
    assert_eq!(banner_of(&pc).as_deref(), dest.to_str());
    assert_ne!(banner_of(&pc).as_deref(), card_custom.to_str());
    assert_eq!(art_of(&pc).as_deref(), card_custom.to_str());
    let l = listing_banner(&pc.root, &game_plan(&pc));
    assert_eq!(l.selected.as_deref(), Some("custom"));
    assert_eq!(l.items[0].id, "custom");
    assert_eq!(l.items[0].path, dest);
}

#[test]
fn a_missing_chosen_banner_is_none_not_the_card() {
    let mut pc = pc();
    put_cached(&pc, "libretro-title", 640, 360);
    set(
        &mut pc,
        &format!("art.banner.dolphin.{KEY}"),
        "gametdb-cover",
    );
    assert!(art_of(&pc).is_some());
    assert_eq!(banner_of(&pc), None);
    set(&mut pc, &format!("art.banner.dolphin.{KEY}"), "custom");
    assert_eq!(banner_of(&pc), None);
}

#[test]
fn banner_config_keys_validate_and_leave_the_file_untouched_on_refusal() {
    let mut pc = pc();
    let key = format!("art.banner.dolphin.{KEY}");
    set(&mut pc, &key, "none");
    assert_eq!(pc.engine.config_get(&key).unwrap(), "none");
    set(&mut pc, &key, "libretro-boxart");
    let file = pc.dir.path().join("config/lemusync/config.toml");
    let file = if file.exists() {
        file
    } else {
        walk_find(pc.dir.path(), "config.toml").expect("config.toml")
    };
    let before = std::fs::read(&file).unwrap();
    for bad in ["bogus", "", "None2"] {
        assert_eq!(code(pc.engine.config_set(&key, &[bad.into()])), "usage");
    }
    for k in [
        "art.banner.nope.abc",
        "art.banner.dolphin.A/B",
        "art.banner.dolphin",
    ] {
        assert!(pc.engine.config_set(k, &["none".into()]).is_err(), "{k}");
    }
    assert_eq!(std::fs::read(&file).unwrap(), before);
    // `none` is a banner value only.
    assert!(
        pc.engine
            .config_set(&format!("art.choice.dolphin.{KEY}"), &["none".into()])
            .is_err()
    );
    assert!(valid_banner_choice("none") && valid_banner_choice("custom"));
    assert!(!valid_choice("none") && !valid_banner_choice("x"));
    pc.engine.config_unset(&key).unwrap();
    assert_eq!(pc.engine.config_get(&key).unwrap(), serde_json::Value::Null);
}

fn walk_find(dir: &Path, name: &str) -> Option<PathBuf> {
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let p = e.path();
        if p.is_dir() {
            if let Some(f) = walk_find(&p, name) {
                return Some(f);
            }
        } else if p.file_name().is_some_and(|n| n == name) {
            return Some(p);
        }
    }
    None
}

#[test]
fn a_banner_import_leaves_the_card_custom_alone_and_replaces_other_extensions() {
    let pc = pc();
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("m.png");
    std::fs::write(&src, png(1280, 720)).unwrap();
    import_banner(&pc.root, "dolphin", KEY, &src).unwrap();
    assert!(!pc.root.join("custom").exists());
    let stale = put_banner(&pc, &format!("{KEY}.jpg"), b"old");
    import_banner(&pc.root, "dolphin", KEY, &src).unwrap();
    assert!(!stale.exists());
    for (e, k) in [("nope", KEY), ("dolphin", "a/b"), ("dolphin", "../x")] {
        assert_eq!(code(import_banner(&pc.root, e, k, &src)), "art_bad_game");
    }
    let text = tmp.path().join("a.png");
    std::fs::write(&text, b"hello").unwrap();
    assert_eq!(
        code(import_banner(&pc.root, "dolphin", KEY, &text)),
        "art_bad_image"
    );
    let mut big = png(10, 10);
    big.resize(9 * 1024 * 1024, 0);
    let bigp = tmp.path().join("big.png");
    std::fs::write(&bigp, big).unwrap();
    assert_eq!(
        code(import_banner(&pc.root, "dolphin", KEY, &bigp)),
        "art_too_large"
    );
    #[cfg(unix)]
    {
        let link = tmp.path().join("link.png");
        std::os::unix::fs::symlink(&src, &link).unwrap();
        assert_eq!(
            code(import_banner(&pc.root, "dolphin", KEY, &link)),
            "art_bad_image"
        );
    }
}

#[cfg(unix)]
#[test]
fn a_symlinked_banner_dir_is_refused() {
    let pc = pc();
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("m.png");
    std::fs::write(&src, png(1280, 720)).unwrap();
    let elsewhere = tmp.path().join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    std::fs::create_dir_all(pc.root.join("banner")).unwrap();
    std::os::unix::fs::symlink(&elsewhere, pc.root.join("banner").join("dolphin")).unwrap();
    assert!(import_banner(&pc.root, "dolphin", KEY, &src).is_err());
    assert_eq!(std::fs::read_dir(&elsewhere).unwrap().count(), 0);
    // And a banner file reached through it is never shown.
    std::fs::write(elsewhere.join(format!("{KEY}.png")), png(10, 10)).unwrap();
    assert_eq!(
        banner_path_for(&pc.root, "dolphin", KEY, Some("custom"), None),
        None
    );
}

#[cfg(unix)]
#[test]
fn a_symlinked_banner_dir_lists_no_custom() {
    let pc = pc();
    let tmp = tempfile::tempdir().unwrap();
    let elsewhere = tmp.path().join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    std::fs::write(elsewhere.join(format!("{KEY}.png")), png(10, 10)).unwrap();
    std::fs::create_dir_all(pc.root.join("banner")).unwrap();
    std::os::unix::fs::symlink(&elsewhere, pc.root.join("banner").join("dolphin")).unwrap();
    let l = listing_banner(&pc.root, &game_plan(&pc));
    assert!(l.items.iter().all(|i| i.id != "custom"), "{:?}", l.items);
}

#[test]
fn an_unknown_banner_value_follows_the_card() {
    let pc = pc();
    let title = put_cached(&pc, "libretro-title", 640, 360);
    assert_eq!(
        banner_path_for(&pc.root, "dolphin", KEY, Some("bogus"), None),
        Some(title)
    );
}

#[test]
fn none_banner_ignores_every_existing_file() {
    let mut pc = pc();
    put_cached(&pc, "libretro-title", 640, 360);
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("m.png");
    std::fs::write(&src, png(1280, 720)).unwrap();
    import_custom(&pc.root, "dolphin", KEY, &src).unwrap();
    import_banner(&pc.root, "dolphin", KEY, &src).unwrap();
    set(&mut pc, &format!("art.choice.dolphin.{KEY}"), "custom");
    set(&mut pc, &format!("art.banner.dolphin.{KEY}"), "none");
    assert_eq!(banner_of(&pc), None);
    assert!(art_of(&pc).is_some());
}
