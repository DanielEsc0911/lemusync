//! The art calls (game-art spec). The daemon only plans (`ArtPlan` over IPC, short timeout);
//! downloads, the cache listing and the custom import run in this process, so a slow image
//! host never delays a sync (B3). The art root is this process's own, never the daemon's (B2).
//! Errors are values: `Failed { code: "art_*" | .. }`, nothing panics.

use std::path::Path;

use lemusync_api::{ArtPlanReport, Request, Response};
use lemusync_engine::art::{
    ArtCode, ArtError, ArtFetcher, ArtGamePlan, ArtPlan, FetchMode, fetch_plan, import_banner,
    import_custom, listing, listing_banner, valid_banner_choice, valid_choice,
};
use lemusync_engine::{EngineError, art_plan_from_report};
use lemusync_ipc::IpcError;

use super::art_model::{ArtFetchDto, ArtListingDto};
use super::calls::{CallError, connect, connection_from, exchange};
use super::flows::READ_TIMEOUT;
use super::model::ConnectionState;
use super::{Link, config};

fn failed(e: &EngineError) -> ConnectionState {
    ConnectionState::Failed {
        code: e.code().into(),
        message: e.to_string(),
    }
}

fn art_failed(code: ArtCode, detail: &str) -> ConnectionState {
    failed(&ArtError::new(code, detail).into())
}

fn choice_key(emulator: &str, key: &str, banner: bool) -> String {
    let kind = if banner { "banner" } else { "choice" };
    format!("art.{kind}.{emulator}.{key}")
}

/// The plan over IPC, with this process's art root.
async fn plan(
    link: &Link,
    root: &Path,
    game: Option<(&str, &str)>,
) -> Result<ArtPlan, ConnectionState> {
    let mut client = connect(link).await?;
    let request = Request::ArtPlan {
        emulator: game.map(|g| g.0.to_owned()),
        key: game.map(|g| g.1.to_owned()),
    };
    match exchange(&mut client, request, READ_TIMEOUT)
        .await
        .map_err(CallError::into_state)?
    {
        Response::ArtPlan(r) => Ok(plan_of(&r, root)),
        _ => Err(connection_from(IpcError::Protocol)),
    }
}

fn plan_of(report: &ArtPlanReport, root: &Path) -> ArtPlan {
    art_plan_from_report(report, root.to_path_buf())
}

fn one(plan: &ArtPlan) -> Result<&ArtGamePlan, ConnectionState> {
    plan.games
        .first()
        .ok_or_else(|| art_failed(ArtCode::BadGame, "game"))
}

/// Downloads art: every game's automatic image, or with `all` every candidate. `emulator` and
/// `key` together limit it to one game. No timeout wraps the downloads; the fetcher has its own.
pub(crate) async fn fetch(
    link: &Link,
    root: &Path,
    fetcher: &dyn ArtFetcher,
    game: Option<(&str, &str)>,
    all: bool,
) -> Result<ArtFetchDto, ConnectionState> {
    let plan = plan(link, root, game).await?;
    let mode = if all {
        FetchMode::All
    } else {
        FetchMode::AutomaticOnly
    };
    let report = fetch_plan(&plan, fetcher, mode)
        .await
        .map_err(|e| failed(&e))?;
    Ok(ArtFetchDto::from(&report))
}

/// What is on disk for one game. No network.
pub(crate) async fn listing_of(
    link: &Link,
    root: &Path,
    emulator: &str,
    key: &str,
    banner: bool,
) -> Result<ArtListingDto, ConnectionState> {
    let plan = plan(link, root, Some((emulator, key))).await?;
    let game = one(&plan)?;
    let found = if banner {
        listing_banner(&plan.root, game)
    } else {
        listing(&plan.root, game)
    };
    Ok(ArtListingDto::new(&found, plan.download))
}

/// Imports the user's own file, then picks it.
pub(crate) async fn import(
    link: &Link,
    root: &Path,
    emulator: &str,
    key: &str,
    path: &str,
    banner: bool,
) -> Result<(), ConnectionState> {
    let plan = plan(link, root, Some((emulator, key))).await?;
    one(&plan)?;
    let src = Path::new(path);
    if banner {
        import_banner(&plan.root, emulator, key, src)
    } else {
        import_custom(&plan.root, emulator, key, src)
    }
    .map_err(|e| failed(&e))?;
    config::set(
        link,
        &choice_key(emulator, key, banner),
        vec!["custom".into()],
    )
    .await
}

/// Picks an image (`Some(id)`) or goes back to automatic (`None`).
pub(crate) async fn choose(
    link: &Link,
    root: &Path,
    emulator: &str,
    key: &str,
    id: Option<&str>,
    banner: bool,
) -> Result<(), ConnectionState> {
    if let Some(id) = id
        && !(if banner {
            valid_banner_choice(id)
        } else {
            valid_choice(id)
        })
    {
        return Err(art_failed(ArtCode::NotFound, id));
    }
    let plan = plan(link, root, Some((emulator, key))).await?;
    one(&plan)?;
    let config_key = choice_key(emulator, key, banner);
    match id {
        Some(id) => config::set(link, &config_key, vec![id.to_owned()]).await,
        None => config::unset(link, &config_key).await,
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::link::fake::{Answer, Fake, Script, error_body};
    use lemusync_api::{ArtCandidateInfo, ArtGameInfo, ConfigOp};
    use lemusync_engine::art::FetchFuture;

    /// A 640x360 PNG for every URL.
    struct PngFetcher;

    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut v = b"\x89PNG\r\n\x1a\n".to_vec();
        v.extend(13u32.to_be_bytes());
        v.extend(b"IHDR");
        v.extend(w.to_be_bytes());
        v.extend(h.to_be_bytes());
        v.extend([8, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        v.extend(b"IDAT");
        v.extend([0; 4]);
        v
    }

    impl ArtFetcher for PngFetcher {
        fn get<'a>(&'a self, _url: &'a str) -> FetchFuture<'a> {
            Box::pin(async { Ok(Some(png(640, 360))) })
        }
    }

    fn report(download: Option<bool>, daemon_root: &str) -> ArtPlanReport {
        ArtPlanReport {
            api_version: lemusync_api::API_VERSION,
            download,
            root: daemon_root.into(),
            games: vec![ArtGameInfo {
                emulator: "dolphin".into(),
                key: "01-gz2e".into(),
                choice: None,
                banner_choice: None,
                candidates: vec![ArtCandidateInfo {
                    id: "libretro-title".into(),
                    orientation: lemusync_api::ArtOrientation::Horizontal,
                    automatic: true,
                    urls: vec![
                        "https://raw.githubusercontent.com/libretro-thumbnails/x/a.png".into(),
                    ],
                }],
            }],
        }
    }

    fn script(replies: Vec<(&'static str, Answer<Response>)>) -> Script {
        Script {
            replies,
            ..Script::default()
        }
    }

    fn plan_reply(download: Option<bool>) -> (&'static str, Answer<Response>) {
        (
            "art_plan",
            Answer::Ok(Response::ArtPlan(report(download, "/daemon/evil/art"))),
        )
    }

    #[tokio::test]
    async fn fetch_downloads_into_the_local_root_never_the_daemons() {
        let dir = tempfile::tempdir().unwrap();
        let fake = Fake::start(script(vec![plan_reply(Some(true))]));
        let got = fetch(&fake.link, dir.path(), &PngFetcher, None, false)
            .await
            .expect("fetch");
        assert_eq!((got.fetched, got.missing, got.failed), (1, 0, 0));
        assert!(dir.path().join("cache").is_dir());
        assert!(!Path::new("/daemon/evil/art").exists());
        assert_eq!(
            fake.requests(),
            [Request::ArtPlan {
                emulator: None,
                key: None
            }]
        );
    }

    #[tokio::test]
    async fn fetch_with_downloads_off_is_a_coded_failure() {
        let dir = tempfile::tempdir().unwrap();
        let fake = Fake::start(script(vec![plan_reply(None)]));
        match fetch(&fake.link, dir.path(), &PngFetcher, None, true).await {
            Err(ConnectionState::Failed { code, .. }) => assert_eq!(code, "art_download_off"),
            other => panic!("{other:?}"),
        }
    }

    #[tokio::test]
    async fn a_daemon_error_comes_back_coded() {
        let dir = tempfile::tempdir().unwrap();
        let fake = Fake::start(script(vec![(
            "art_plan",
            Answer::Error(error_body("art_bad_game")),
        )]));
        match listing_of(&fake.link, dir.path(), "dolphin", "01-gz2e", false).await {
            Err(ConnectionState::Failed { code, .. }) => assert_eq!(code, "art_bad_game"),
            other => panic!("{other:?}"),
        }
    }

    #[tokio::test]
    async fn listing_shows_what_a_fetch_cached() {
        let dir = tempfile::tempdir().unwrap();
        let fake = Fake::start(script(vec![plan_reply(Some(true))]));
        fetch(
            &fake.link,
            dir.path(),
            &PngFetcher,
            Some(("dolphin", "01-gz2e")),
            true,
        )
        .await
        .expect("fetch");
        let l = listing_of(&fake.link, dir.path(), "dolphin", "01-gz2e", false)
            .await
            .expect("listing");
        assert_eq!(l.download, Some(true));
        assert_eq!(l.items.len(), 1);
        let i = &l.items[0];
        assert_eq!(
            (i.id.as_str(), i.width, i.height),
            ("libretro-title", 640, 360)
        );
        assert!(i.path.starts_with(&dir.path().display().to_string()));
        assert_eq!(
            fake.requests()[0],
            Request::ArtPlan {
                emulator: Some("dolphin".into()),
                key: Some("01-gz2e".into())
            }
        );
    }

    #[tokio::test]
    async fn import_copies_the_file_then_sets_the_choice() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("mine.png");
        std::fs::write(&src, png(100, 200)).unwrap();
        let root = dir.path().join("art");
        let fake = Fake::start(script(vec![
            plan_reply(Some(true)),
            ("config_set", Answer::Ok(Response::Done)),
        ]));
        import(
            &fake.link,
            &root,
            "dolphin",
            "01-gz2e",
            src.to_str().unwrap(),
            false,
        )
        .await
        .expect("import");
        assert!(root.join("custom/dolphin/01-gz2e.png").is_file());
        assert_eq!(
            fake.requests().last(),
            Some(&Request::Config(ConfigOp::Set {
                key: "art.choice.dolphin.01-gz2e".into(),
                values: vec!["custom".into()]
            }))
        );
    }

    #[tokio::test]
    async fn a_bad_import_sets_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("notes.png");
        std::fs::write(&src, b"not an image").unwrap();
        let fake = Fake::start(script(vec![plan_reply(Some(true))]));
        match import(
            &fake.link,
            dir.path(),
            "dolphin",
            "01-gz2e",
            src.to_str().unwrap(),
            false,
        )
        .await
        {
            Err(ConnectionState::Failed { code, .. }) => assert_eq!(code, "art_bad_image"),
            other => panic!("{other:?}"),
        }
        assert_eq!(fake.requests().len(), 1);
    }

    #[tokio::test]
    async fn choose_sets_unsets_and_checks_the_id_first() {
        let dir = tempfile::tempdir().unwrap();
        let fake = Fake::start(script(vec![
            plan_reply(Some(true)),
            ("config_set", Answer::Ok(Response::Done)),
            ("config_unset", Answer::Ok(Response::Done)),
        ]));
        let k = "art.choice.dolphin.01-gz2e";
        choose(
            &fake.link,
            dir.path(),
            "dolphin",
            "01-gz2e",
            Some("gametdb-cover"),
            false,
        )
        .await
        .expect("set");
        choose(&fake.link, dir.path(), "dolphin", "01-gz2e", None, false)
            .await
            .expect("unset");
        let reqs = fake.requests();
        assert_eq!(
            reqs[1],
            Request::Config(ConfigOp::Set {
                key: k.into(),
                values: vec!["gametdb-cover".into()]
            })
        );
        assert_eq!(reqs[3], Request::Config(ConfigOp::Unset { key: k.into() }));
        let before = fake.requests().len();
        match choose(
            &fake.link,
            dir.path(),
            "dolphin",
            "01-gz2e",
            Some("../x"),
            false,
        )
        .await
        {
            Err(ConnectionState::Failed { code, .. }) => assert_eq!(code, "art_not_found"),
            other => panic!("{other:?}"),
        }
        assert_eq!(fake.requests().len(), before);
    }

    #[tokio::test]
    async fn listing_selected_follows_banner_or_card_choice() {
        let dir = tempfile::tempdir().unwrap();
        let reply = || {
            let mut r = report(Some(true), "/daemon/evil/art");
            r.games[0].choice = Some("libretro-title".into());
            r.games[0].banner_choice = Some("none".into());
            ("art_plan", Answer::Ok(Response::ArtPlan(r)))
        };
        let fake = Fake::start(script(vec![reply()]));
        let b = listing_of(&fake.link, dir.path(), "dolphin", "01-gz2e", true)
            .await
            .unwrap();
        assert_eq!(b.selected.as_deref(), Some("none"));
        let fake = Fake::start(script(vec![reply()]));
        let c = listing_of(&fake.link, dir.path(), "dolphin", "01-gz2e", false)
            .await
            .unwrap();
        assert_eq!(c.selected.as_deref(), Some("libretro-title"));
    }

    #[tokio::test]
    async fn banner_choose_none_is_set_and_card_none_is_refused_before_any_write() {
        let dir = tempfile::tempdir().unwrap();
        let fake = Fake::start(script(vec![
            plan_reply(Some(true)),
            ("config_set", Answer::Ok(Response::Done)),
        ]));
        choose(
            &fake.link,
            dir.path(),
            "dolphin",
            "01-gz2e",
            Some("none"),
            true,
        )
        .await
        .expect("banner none");
        assert_eq!(
            fake.requests().last(),
            Some(&Request::Config(ConfigOp::Set {
                key: "art.banner.dolphin.01-gz2e".into(),
                values: vec!["none".into()]
            }))
        );
        let fake = Fake::start(script(vec![plan_reply(Some(true))]));
        match choose(
            &fake.link,
            dir.path(),
            "dolphin",
            "01-gz2e",
            Some("none"),
            false,
        )
        .await
        {
            Err(ConnectionState::Failed { code, .. }) => assert_eq!(code, "art_not_found"),
            other => panic!("{other:?}"),
        }
        assert_eq!(fake.requests().len(), 0);
    }

    #[tokio::test]
    async fn banner_import_writes_under_banner_and_leaves_custom_alone() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("mine.png");
        std::fs::write(&src, png(100, 200)).unwrap();
        let root = dir.path().join("art");
        let fake = Fake::start(script(vec![
            plan_reply(Some(true)),
            ("config_set", Answer::Ok(Response::Done)),
        ]));
        import(
            &fake.link,
            &root,
            "dolphin",
            "01-gz2e",
            src.to_str().unwrap(),
            true,
        )
        .await
        .expect("import");
        assert!(root.join("banner/dolphin/01-gz2e.png").is_file());
        assert!(!root.join("custom").exists());
        assert_eq!(
            fake.requests().last(),
            Some(&Request::Config(ConfigOp::Set {
                key: "art.banner.dolphin.01-gz2e".into(),
                values: vec!["custom".into()]
            }))
        );
    }
}
