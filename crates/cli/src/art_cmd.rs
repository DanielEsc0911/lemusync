//! `lemusync art list | set | fetch` (config-and-cli §Commands, ui/game-art). The daemon only
//! plans (`art_plan`); downloads, the cache listing and the custom import run in this process,
//! so a slow image host never delays a sync (B3).

use std::path::{Path, PathBuf};

use clap::{Args, Subcommand};
use fluent_bundle::FluentValue;
use lemusync_engine::EngineError;
use lemusync_engine::art::{
    ArtCode, ArtError, ArtFetchReport, ArtFetcher, ArtGamePlan, ArtListing, ArtPlan, FetchMode,
    HttpFetcher, Orientation, art_path_for, banner_path_for, fetch_plan, import_banner,
    import_custom, listing, listing_banner,
};
use serde_json::json;

use crate::daemon_client::Api;
use crate::i18n::{I18n, s};
use crate::output;

#[derive(Subcommand)]
pub enum ArtCmd {
    List {
        game: String,
        #[arg(long)]
        emu: Option<String>,
        #[arg(long)]
        banner: bool,
    },
    Set(SetArgs),
    Fetch,
}

#[derive(Args)]
pub struct SetArgs {
    game: String,
    #[arg(long)]
    emu: Option<String>,
    #[arg(long, group = "what")]
    auto: bool,
    #[arg(long, group = "what", value_name = "ID")]
    candidate: Option<String>,
    #[arg(long, group = "what", value_name = "PATH")]
    file: Option<PathBuf>,
    #[arg(long, group = "what")]
    none: bool,
    #[arg(long)]
    banner: bool,
}

fn choice_key(emulator: &str, key: &str, banner: bool) -> String {
    let what = if banner { "banner" } else { "choice" };
    format!("art.{what}.{emulator}.{key}")
}

fn off() -> EngineError {
    ArtError::new(ArtCode::DownloadOff, "art.download").into()
}

/// The one game's plan entry.
fn one(plan: &ArtPlan) -> Result<&ArtGamePlan, EngineError> {
    plan.games
        .first()
        .ok_or_else(|| ArtError::new(ArtCode::BadGame, "game").into())
}

/// The id of the image the card shows: what `art_path_for` picks, found in the listing.
fn shown_id<'a>(
    plan: &ArtPlan,
    game: &ArtGamePlan,
    l: &'a ArtListing,
    banner: bool,
) -> Option<&'a str> {
    let path = if banner {
        banner_path_for(
            &plan.root,
            &game.emulator,
            &game.key,
            game.banner_choice.as_deref(),
            game.choice.as_deref(),
        )?
    } else {
        art_path_for(
            &plan.root,
            &game.emulator,
            &game.key,
            game.choice.as_deref(),
        )?
    };
    l.items
        .iter()
        .find(|i| i.path == path)
        .map(|i| i.id.as_str())
}

fn orientation_key(o: Orientation) -> &'static str {
    match o {
        Orientation::Horizontal => "art-horizontal",
        Orientation::Vertical => "art-vertical",
    }
}

fn orientation_json(o: Orientation) -> &'static str {
    match o {
        Orientation::Horizontal => "horizontal",
        Orientation::Vertical => "vertical",
    }
}

/// One line per item: id, orientation, `WxH`, and `*` on the one shown.
fn item_lines(t: &I18n, l: &ArtListing, shown: Option<&str>) -> Vec<String> {
    l.items
        .iter()
        .map(|i| {
            let mark = if shown == Some(i.id.as_str()) {
                " *"
            } else {
                ""
            };
            format!(
                "{}  {}  {}x{}{mark}",
                i.id,
                t.t(orientation_key(i.orientation), &[]),
                i.width,
                i.height
            )
        })
        .collect()
}

fn fetch_json(r: &ArtFetchReport) -> serde_json::Value {
    let refs = |v: &[lemusync_engine::art::ArtRef]| {
        v.iter()
            .map(|a| json!({"emulator": a.emulator, "key": a.key, "candidate": a.candidate}))
            .collect::<Vec<_>>()
    };
    json!({
        "fetched": refs(&r.fetched),
        "missing": refs(&r.missing),
        "failed": r.failed.iter().map(|f| json!({
            "emulator": f.target.emulator, "key": f.target.key,
            "candidate": f.target.candidate, "code": f.code.as_str(),
        })).collect::<Vec<_>>(),
    })
}

fn plain_http() -> Result<Box<dyn ArtFetcher>, EngineError> {
    Ok(Box::new(HttpFetcher::new()?))
}

/// # Errors
/// The engine's, with the `art_*` codes of the spec.
pub async fn run(api: &mut Api, cmd: &ArtCmd, t: &I18n, json: bool) -> Result<(), EngineError> {
    run_with(api, cmd, t, json, &plain_http).await
}

/// [`run`] with the fetcher made on demand (tests pass a fake).
///
/// # Errors
/// The engine's, with the `art_*` codes of the spec.
pub async fn run_with(
    api: &mut Api,
    cmd: &ArtCmd,
    t: &I18n,
    json: bool,
    fetcher: &dyn Fn() -> Result<Box<dyn ArtFetcher>, EngineError>,
) -> Result<(), EngineError> {
    match cmd {
        ArtCmd::List { game, emu, banner } => {
            list(api, game, emu.as_deref(), *banner, t, json, fetcher).await
        }
        ArtCmd::Set(a) => set(api, a, t, json).await,
        ArtCmd::Fetch => fetch(api, t, json, fetcher).await,
    }
}

async fn list(
    api: &mut Api,
    game: &str,
    emu: Option<&str>,
    banner: bool,
    t: &I18n,
    json: bool,
    fetcher: &dyn Fn() -> Result<Box<dyn ArtFetcher>, EngineError>,
) -> Result<(), EngineError> {
    let (emulator, key) = api.resolve_game(game, emu).await?;
    let plan = api.art_plan(Some((emulator, key))).await?;
    let on = plan.download == Some(true);
    let mut failed = 0;
    if on {
        let report = fetch_plan(&plan, fetcher()?.as_ref(), FetchMode::All).await?;
        failed = report.failed.len();
    }
    let g = one(&plan)?;
    let l = if banner {
        listing_banner(&plan.root, g)
    } else {
        listing(&plan.root, g)
    };
    let shown = shown_id(&plan, g, &l, banner).map(str::to_owned);
    if json {
        output::json(&json!({
            "api_version": lemusync_api::API_VERSION,
            "emulator": g.emulator,
            "key": g.key,
            "download": plan.download,
            "selected": l.selected,
            "shown": shown,
            "failed": failed,
            "items": l.items.iter().map(|i| json!({
                "id": i.id,
                "orientation": orientation_json(i.orientation),
                "width": i.width,
                "height": i.height,
                "shown": shown.as_deref() == Some(i.id.as_str()),
            })).collect::<Vec<_>>(),
        }));
        return Ok(());
    }
    for line in item_lines(t, &l, shown.as_deref()) {
        println!("{line}");
    }
    if l.items.is_empty() {
        output::line(t, "art-none", &[]);
    }
    if !on {
        output::line(t, "art-download-off-hint", &[]);
    }
    if failed > 0 {
        eprintln!(
            "{}",
            t.t("art-fetch-failed", &[("count", FluentValue::from(failed))])
        );
    }
    Ok(())
}

async fn set(api: &mut Api, a: &SetArgs, t: &I18n, json: bool) -> Result<(), EngineError> {
    if a.none && !a.banner {
        return Err(EngineError::Usage("art_none_needs_banner".into()));
    }
    if !a.auto && !a.none && a.candidate.is_none() && a.file.is_none() {
        return Err(EngineError::Usage("art_set_needs_choice".into()));
    }
    let (emulator, key) = api.resolve_game(&a.game, a.emu.as_deref()).await?;
    let plan = api.art_plan(Some((emulator.clone(), key.clone()))).await?;
    let g = one(&plan)?;
    let config_key = choice_key(&emulator, &key, a.banner);
    let value = if a.auto {
        api.config_unset(&config_key).await?;
        None
    } else if a.none {
        api.config_set(&config_key, &["none".to_owned()]).await?;
        Some("none".to_owned())
    } else if let Some(id) = &a.candidate {
        let l = if a.banner {
            listing_banner(&plan.root, g)
        } else {
            listing(&plan.root, g)
        };
        if !l.items.iter().any(|i| i.id == *id && i.id != "custom") {
            return Err(ArtError::new(ArtCode::NotFound, id).into());
        }
        api.config_set(&config_key, std::slice::from_ref(id))
            .await?;
        Some(id.clone())
    } else {
        let src: &Path = a.file.as_deref().unwrap_or(Path::new(""));
        if a.banner {
            import_banner(&plan.root, &emulator, &key, src)?;
        } else {
            import_custom(&plan.root, &emulator, &key, src)?;
        }
        api.config_set(&config_key, &["custom".to_owned()]).await?;
        Some("custom".to_owned())
    };
    if json {
        output::json(&json!({
            "api_version": lemusync_api::API_VERSION,
            "emulator": emulator,
            "key": key,
            "choice": value,
        }));
    } else {
        let args = [("game", s(format!("{emulator}/{key}")))];
        match value {
            None => output::line(t, "art-set-auto", &args),
            Some(v) => output::line(t, "art-set-done", &[args[0].clone(), ("choice", s(v))]),
        }
    }
    Ok(())
}

async fn fetch(
    api: &mut Api,
    t: &I18n,
    json: bool,
    fetcher: &dyn Fn() -> Result<Box<dyn ArtFetcher>, EngineError>,
) -> Result<(), EngineError> {
    let plan = api.art_plan(None).await?;
    if plan.download != Some(true) {
        return Err(off());
    }
    let report = fetch_plan(&plan, fetcher()?.as_ref(), FetchMode::AutomaticOnly).await?;
    if json {
        let mut v = fetch_json(&report);
        v["api_version"] = json!(lemusync_api::API_VERSION);
        output::json(&v);
    } else {
        output::line(
            t,
            "art-fetch-done",
            &[
                ("fetched", FluentValue::from(report.fetched.len())),
                ("missing", FluentValue::from(report.missing.len())),
                ("failed", FluentValue::from(report.failed.len())),
            ],
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use lemusync_engine::art::FetchFuture;
    use lemusync_engine::{DisabledSecrets, Engine, EngineEnv, Locations};

    /// Serves a 640x360 PNG for every URL.
    struct Fake;

    impl ArtFetcher for Fake {
        fn get<'a>(&'a self, _url: &'a str) -> FetchFuture<'a> {
            let mut v = b"\x89PNG\r\n\x1a\n".to_vec();
            v.extend(13u32.to_be_bytes());
            v.extend(b"IHDR");
            v.extend(640u32.to_be_bytes());
            v.extend(360u32.to_be_bytes());
            v.extend([8, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            v.extend(b"IDAT");
            v.extend([0; 4]);
            Box::pin(async move { Ok(Some(v)) })
        }
    }

    #[allow(clippy::unnecessary_wraps)] // the shape `run_with` takes
    fn fake() -> Result<Box<dyn ArtFetcher>, EngineError> {
        Ok(Box::new(Fake))
    }

    fn api(dir: &Path) -> Api {
        let mut env = EngineEnv::system().unwrap();
        env.locations = Locations::under(dir);
        env.secrets = std::sync::Arc::new(DisabledSecrets);
        let mut e = Engine::open(env).unwrap();
        let rom = dir.join("Legend of Zelda, The - Twilight Princess (USA).iso");
        std::fs::write(&rom, b"").unwrap();
        e.config_set(
            "emulators.dolphin.games.01-gz2e",
            &[rom.display().to_string()],
        )
        .unwrap();
        Api::Local(Box::new(e))
    }

    #[tokio::test]
    async fn fetch_and_list_download_through_the_fetcher_when_downloads_are_on() {
        let dir = tempfile::tempdir().unwrap();
        let mut api = api(dir.path());
        let t = I18n::new("en");
        let refused = run_with(&mut api, &ArtCmd::Fetch, &t, true, &fake).await;
        assert_eq!(refused.unwrap_err().code(), "art_download_off");
        api.config_set("art.download", &["true".to_owned()])
            .await
            .unwrap();
        run_with(&mut api, &ArtCmd::Fetch, &t, true, &fake)
            .await
            .unwrap();
        let plan = api.art_plan(None).await.unwrap();
        let l = listing(&plan.root, &plan.games[0]);
        // Automatic fetch stops at the first image that is there.
        assert_eq!(l.items.len(), 1);
        let cmd = ArtCmd::List {
            game: "01-gz2e".into(),
            emu: None,
            banner: false,
        };
        run_with(&mut api, &cmd, &t, true, &fake).await.unwrap();
        let l = listing(&plan.root, &plan.games[0]);
        assert_eq!(l.items.len(), 5, "list downloads every candidate");
        let lines = item_lines(&t, &l, Some("libretro-title"));
        assert_eq!(lines[0], "libretro-title  horizontal  640x360 *");
    }
}
