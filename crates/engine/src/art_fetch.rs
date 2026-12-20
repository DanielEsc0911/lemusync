//! Downloading game art (D71, D72), in the caller's process and never on the engine service.
//! The fetcher sits behind a small trait so tests need no network. Async only.

use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::time::{Duration, SystemTime};

use lemusync_core::art::{Candidate, url_allowed};
use lemusync_core::image_sniff::{MAX_BYTES, extension, sniff};
use tokio::sync::Semaphore;

use crate::art::{
    ArtCode, ArtError, ArtGamePlan, ArtPlan, cache_dir, cache_file, cached, check_target,
};
use crate::{EngineError, fsx};

/// Downloads at a time.
const PERMITS: usize = 2;
/// A miss marker is retried after this long.
const MISS_TTL: Duration = Duration::from_hours(168);
/// Redirects followed, at most.
const MAX_HOPS: usize = 3;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const TOTAL_TIMEOUT: Duration = Duration::from_secs(30);

pub type FetchFuture<'a> =
    Pin<Box<dyn Future<Output = Result<Option<Vec<u8>>, ArtError>> + Send + 'a>>;

/// Gets one URL. `Ok(None)` is a 404. A body over 8 MiB is `art_too_large`; a transport
/// failure or any other status is `art_network`.
pub trait ArtFetcher: Send + Sync {
    fn get<'a>(&'a self, url: &'a str) -> FetchFuture<'a>;
}

/// May a redirect to `next` be followed, `hops` redirects in? Only to an allowed URL, at
/// most [`MAX_HOPS`] times (D71).
#[must_use]
pub(crate) fn redirect_allowed(next: &str, hops: usize) -> bool {
    hops <= MAX_HOPS && url_allowed(next)
}

/// The real fetcher: the store's TLS setup, https only, redirects re-checked.
pub struct HttpFetcher {
    client: reqwest::Client,
}

impl HttpFetcher {
    /// # Errors
    /// `Store` if TLS or the client can't be set up.
    pub fn new() -> Result<Self, EngineError> {
        let policy = reqwest::redirect::Policy::custom(|attempt| {
            // `previous` holds the URLs already visited, the first request included.
            if redirect_allowed(attempt.url().as_str(), attempt.previous().len()) {
                attempt.follow()
            } else {
                attempt.error("redirect refused")
            }
        });
        let client = lemusync_store::http::http_client_builder()?
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(TOTAL_TIMEOUT)
            .redirect(policy)
            .build()
            .map_err(|e| {
                lemusync_store::StoreError::new(
                    lemusync_store::ErrorClass::Permanent,
                    &e.to_string(),
                )
            })?;
        Ok(Self { client })
    }

    async fn fetch(&self, url: &str) -> Result<Option<Vec<u8>>, ArtError> {
        let net = |why: &str| ArtError::new(ArtCode::Network, why);
        if !url_allowed(url) {
            return Err(net("url not allowed"));
        }
        let mut resp = self.client.get(url).send().await.map_err(|e| {
            net(if e.is_timeout() {
                "timeout"
            } else if e.is_connect() {
                "connect"
            } else if e.is_redirect() {
                "redirect"
            } else {
                "request"
            })
        })?;
        let status = resp.status();
        if status == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !status.is_success() {
            return Err(net(&format!("status {}", status.as_u16())));
        }
        let too_large = || ArtError::new(ArtCode::TooLarge, "body");
        if resp.content_length().is_some_and(|n| n > MAX_BYTES as u64) {
            return Err(too_large());
        }
        let mut body = Vec::new();
        while let Some(chunk) = resp.chunk().await.map_err(|_| net("body"))? {
            if body.len() + chunk.len() > MAX_BYTES {
                return Err(too_large());
            }
            body.extend_from_slice(&chunk);
        }
        Ok(Some(body))
    }
}

impl ArtFetcher for HttpFetcher {
    fn get<'a>(&'a self, url: &'a str) -> FetchFuture<'a> {
        Box::pin(self.fetch(url))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FetchMode {
    /// Each game's automatic candidates in order, stopping at the first cached or fetched.
    AutomaticOnly,
    /// Every candidate of every game (the picker).
    All,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArtRef {
    pub emulator: String,
    pub key: String,
    /// A candidate id; empty for a failure that is about the whole game.
    pub candidate: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArtFailure {
    pub target: ArtRef,
    pub code: ArtCode,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ArtFetchReport {
    pub fetched: Vec<ArtRef>,
    /// A 404, or an image that failed the check: a `.miss` marker was written.
    pub missing: Vec<ArtRef>,
    /// Network errors: nothing was written, the next fetch retries.
    pub failed: Vec<ArtFailure>,
}

impl ArtFetchReport {
    fn merge(&mut self, other: Self) {
        self.fetched.extend(other.fetched);
        self.missing.extend(other.missing);
        self.failed.extend(other.failed);
    }
}

fn miss_fresh(path: &Path) -> bool {
    // A future mtime (clock skew) counts as fresh.
    let Ok(t) = std::fs::symlink_metadata(path).and_then(|m| m.modified()) else {
        return false;
    };
    SystemTime::now()
        .duration_since(t)
        .map_or(true, |age| age < MISS_TTL)
}

/// Downloads what the plan's games are missing into `<plan.root>/cache`. Atomic writes, so two
/// callers can't corrupt a file. At most two requests run at once.
///
/// # Errors
/// `art_download_off` unless `plan.download` is `Some(true)`; `Io` if the cache can't be
/// written. Per-image problems are in the report, a game that isn't a bundled emulator's game
/// is a `art_bad_game` failure there.
pub async fn fetch_plan(
    plan: &ArtPlan,
    fetcher: &dyn ArtFetcher,
    mode: FetchMode,
) -> Result<ArtFetchReport, EngineError> {
    if plan.download != Some(true) {
        return Err(ArtError::new(ArtCode::DownloadOff, "art.download").into());
    }
    let permits = Semaphore::new(PERMITS);
    let jobs = plan
        .games
        .iter()
        .map(|g| fetch_game(&plan.root, g, fetcher, &permits, mode));
    let mut report = ArtFetchReport::default();
    for part in futures_util::future::join_all(jobs).await {
        report.merge(part);
    }
    Ok(report)
}

async fn fetch_game(
    root: &Path,
    game: &ArtGamePlan,
    fetcher: &dyn ArtFetcher,
    permits: &Semaphore,
    mode: FetchMode,
) -> ArtFetchReport {
    let mut report = ArtFetchReport::default();
    let target = |candidate: &str| ArtRef {
        emulator: game.emulator.clone(),
        key: game.key.clone(),
        candidate: candidate.to_owned(),
    };
    if check_target(&game.emulator, &game.key).is_err() {
        report.failed.push(ArtFailure {
            target: target(""),
            code: ArtCode::BadGame,
        });
        return report;
    }
    let automatic = mode == FetchMode::AutomaticOnly;
    for cand in game.candidates.iter().filter(|c| !automatic || c.automatic) {
        let done = cached(root, &game.emulator, &game.key, cand.id).is_some();
        let marker = cache_file(root, &game.emulator, &game.key, cand.id, "miss");
        if done || miss_fresh(&marker) {
            if done && automatic {
                break;
            }
            continue;
        }
        let outcome = fetch_candidate(root, game, cand, fetcher, permits)
            .await
            .unwrap_or(Outcome::Failed(ArtCode::Io));
        match outcome {
            Outcome::Fetched => {
                report.fetched.push(target(cand.id));
                if automatic {
                    break;
                }
            }
            Outcome::Missing => report.missing.push(target(cand.id)),
            Outcome::Failed(code) => report.failed.push(ArtFailure {
                target: target(cand.id),
                code,
            }),
        }
    }
    report
}

enum Outcome {
    Fetched,
    Missing,
    Failed(ArtCode),
}

/// Tries a candidate's URLs in order. A 404 or a bad image moves on to the next URL; when
/// none worked and none failed on the network, a `.miss` marker is written (D72).
async fn fetch_candidate(
    root: &Path,
    game: &ArtGamePlan,
    cand: &Candidate,
    fetcher: &dyn ArtFetcher,
    permits: &Semaphore,
) -> Result<Outcome, EngineError> {
    let mut network = None;
    for url in &cand.urls {
        if !url_allowed(url) {
            network = Some(ArtCode::Network);
            continue;
        }
        let got = {
            let _permit = permits
                .acquire()
                .await
                .map_err(|_| EngineError::Io("art downloads stopped".into()))?;
            fetcher.get(url).await
        };
        let bytes = match got {
            Ok(Some(b)) => b,
            Ok(None) => continue,
            Err(e) if e.code == ArtCode::TooLarge => continue,
            Err(e) => {
                network = Some(e.code);
                continue;
            }
        };
        // Bad magic, a bad header or an oversize body: all a miss (D72).
        let Ok(info) = sniff(&bytes) else {
            continue;
        };
        let dest = cache_file(
            root,
            &game.emulator,
            &game.key,
            cand.id,
            extension(info.format),
        );
        fsx::ensure_no_symlinks(root, &dest)?;
        fsx::write_atomic(&dest, &bytes)?;
        let marker = cache_file(root, &game.emulator, &game.key, cand.id, "miss");
        if marker.is_file() {
            let _ = std::fs::remove_file(marker);
        }
        return Ok(Outcome::Fetched);
    }
    if let Some(code) = network {
        return Ok(Outcome::Failed(code));
    }
    let marker = cache_file(root, &game.emulator, &game.key, cand.id, "miss");
    fsx::ensure_no_symlinks(root, &cache_dir(root, &game.emulator, &game.key))?;
    fsx::ensure_no_symlinks(root, &marker)?;
    fsx::write_atomic(&marker, b"")?;
    Ok(Outcome::Missing)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "https://art.gametdb.com/wii/coverHQ/US/GZ2E01.png";

    #[test]
    fn a_future_miss_marker_is_fresh() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.miss");
        let f = std::fs::File::create(&p).unwrap();
        f.set_modified(SystemTime::now() + Duration::from_hours(48))
            .unwrap();
        assert!(miss_fresh(&p));
    }

    #[test]
    fn redirects_stay_on_the_two_hosts_and_stop_after_three_hops() {
        assert!(redirect_allowed(GOOD, 1));
        assert!(redirect_allowed(GOOD, 3));
        assert!(!redirect_allowed(GOOD, 4), "a fourth hop");
        for bad in [
            "https://evil.example/x.png",
            "http://art.gametdb.com/wii/coverHQ/US/GZ2E01.png",
            "https://art.gametdb.com.evil.example/a.png",
            "https://art.gametdb.com@evil.example/a.png",
            "https://art.gametdb.com:8443/a.png",
            "https://raw.githubusercontent.com/other-org/x/master/a.png",
            "https://art.gametdb.com/a/../b.png",
            "https://art.gametdb.com/a%2e%2e/b.png",
        ] {
            assert!(!redirect_allowed(bad, 1), "{bad}");
        }
        assert!(redirect_allowed(
            "https://raw.githubusercontent.com/libretro-thumbnails/Nintendo_-_GameCube/master/Named_Snaps/A.png",
            1
        ));
    }
}
