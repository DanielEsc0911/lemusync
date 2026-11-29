//! Launcher mode, `lemusync play` (sync-model §Launcher mode): pull, lease, launch, renew while
//! the emulator runs, then quiet period, snapshot, upload, release. One session covers every
//! save stream of the game (D59): one for Cemu, every `.gci` of a Dolphin game.
//!
//! The emulator's blocking `wait` runs on `spawn_blocking` while this task keeps `&mut Engine`
//! and renews the leases on a tokio interval. A failed renewal is a warning and is retried; it
//! never touches the game. Every lease is released on every path after it was taken, by a drop
//! guard if the future is dropped (D6: a lease left behind by a crash only goes stale). A failed upload after exit leaves the files and the
//! stream's base untouched, so the next sync sees them as changed and uploads them (B3).

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use lemusync_api::{
    API_VERSION, ConflictInfo, PlayEvent, PlayLease, PlayReport, StreamAction, StreamReport,
    Warning, WarningCode,
};
use lemusync_core::lease::RENEW_MS;
use lemusync_core::{StreamId, VersionId};

use crate::discover::{SaveFolder, save_folder};
use crate::lease::{Acquire, LeaseGuard, LeaseHandle};
use crate::process::Launcher;
use crate::sync::process_names;
use crate::{Engine, EngineError, fsx, now_ms};

/// The player's answer when another device holds the stream's lease.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeaseChoice {
    /// Poll every 10 s until the lease is free.
    Wait,
    /// Play without the lease; a divergence becomes a conflict, never a loss (D6).
    PlayAnyway,
    /// Take over a stale lease. Refused for a live one.
    TakeOver,
}

/// Questions `play` asks the player. The CLI answers them; tests script them.
/// An `Err` (e.g. `LeaseHeld`, `NeedsDecision` when there is no terminal) stops `play` before launch.
pub trait PlayPrompt: Send + Sync {
    /// `by` holds the lease, last renewed `renewed_ago_s` ago; `stale` once it expired.
    ///
    /// # Errors
    /// Whatever stops `play`, returned as is.
    fn lease_held(
        &self,
        by: &str,
        renewed_ago_s: u64,
        stale: bool,
    ) -> Result<LeaseChoice, EngineError>;
    /// The stream has a conflict: the head to keep, or `None` to play this device's copy.
    ///
    /// # Errors
    /// Whatever stops `play`, returned as is.
    fn conflict(&self, c: &ConflictInfo) -> Result<Option<VersionId>, EngineError>;
    /// Live status for each step; ignored by default.
    fn event(&self, _e: PlayEvent) {}
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Timings {
    renew: Duration,
    poll: Duration,
    quiet: Duration,
}

impl Default for Timings {
    fn default() -> Self {
        Self {
            renew: Duration::from_millis(RENEW_MS.unsigned_abs()),
            poll: Duration::from_secs(10),
            quiet: Duration::from_secs(10),
        }
    }
}

/// Newest modification time under `dir` in Unix ms (symlinks are not followed).
fn newest_mtime(dir: &Path) -> i64 {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .filter_map(|e| {
            let m = std::fs::symlink_metadata(e.path()).ok()?;
            let own = fsx::mtime_ms(&m);
            Some(if m.is_dir() {
                own.max(newest_mtime(&e.path()))
            } else {
                own
            })
        })
        .max()
        .unwrap_or(0)
}

/// Waits until no file under any of `dirs` changed for `quiet` (sync-model §Snapshot rules).
async fn wait_quiet(dirs: &[PathBuf], quiet: Duration) {
    let quiet_ms = i64::try_from(quiet.as_millis()).unwrap_or(i64::MAX);
    loop {
        let now = i64::try_from(now_ms()).unwrap_or(i64::MAX);
        let newest = dirs.iter().map(|d| newest_mtime(d)).max().unwrap_or(0);
        let left = quiet_ms.saturating_sub(now.saturating_sub(newest));
        if left <= 0 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(left.unsigned_abs())).await;
    }
}

/// The `GC` region folder a disc's saves go to, from the region letter of its game code (the
/// 4th letter: `01-gz2e` → `E`): Dolphin's `GetDirectoryForRegion` names them `USA`, `EUR`
/// and `JAP`. `None` for a key without a game code or another region letter.
fn region_dir(key: &str) -> Option<&'static str> {
    let code = key.split('-').nth(1)?;
    match code.chars().nth(3)?.to_ascii_uppercase() {
        'E' => Some("USA"),
        'P' => Some("EUR"),
        'J' => Some("JAP"),
        _ => None,
    }
}

fn is_conflict(r: &StreamReport) -> bool {
    matches!(
        r.action,
        StreamAction::Conflict | StreamAction::UploadThenConflict
    )
}

/// How telling an action is in a summary of several streams: the highest wins.
fn weight(a: StreamAction) -> u8 {
    match a {
        StreamAction::Nothing => 0,
        StreamAction::Skipped => 1,
        StreamAction::Adopt => 2,
        StreamAction::RemoteBehind => 3,
        StreamAction::LocalMissing => 4,
        StreamAction::NeedsAccount => 5,
        StreamAction::FastForward => 6,
        StreamAction::Resolved => 7,
        StreamAction::Upload => 8,
        StreamAction::Conflict => 9,
        StreamAction::UploadThenConflict => 10,
    }
}

/// `PlayReport.pulled`/`uploaded`: the one stream's report as is, else a summary named after
/// `game` (the most telling action, files and bytes added up, no version or heads).
fn summary(
    game: &str,
    player: &str,
    emulator: &str,
    account: &str,
    list: &[StreamReport],
) -> StreamReport {
    if let [one] = list {
        return one.clone();
    }
    StreamReport {
        player: list
            .first()
            .map_or_else(|| player.to_owned(), |r| r.player.clone()),
        emulator: emulator.to_owned(),
        game: game.to_owned(),
        account: Some(account.to_owned()),
        action: list
            .iter()
            .map(|r| r.action)
            .max_by_key(|a| weight(*a))
            .unwrap_or(StreamAction::Nothing),
        version: None,
        heads: vec![],
        done: list.iter().all(|r| r.done),
        files: list.iter().map(|r| r.files).sum(),
        bytes: list.iter().map(|r| r.bytes).sum(),
    }
}

/// The save streams one `play` covers ([`Engine::owned_streams`]).
struct Owned {
    /// What the command named, resolved: the catalog key, or the one stream.
    key: String,
    /// The player's streams the game owns now, sorted.
    streams: Vec<String>,
    /// For a `stream_prefix` game named by its catalog key: the emulator's catalog keys
    /// (with `key`), to find the streams a session creates. `None`: the set is fixed.
    owners: Option<Vec<String>>,
}

impl Owned {
    /// True when `stream` belongs to this game by key prefix (`game_ref::owner`).
    fn owns(&self, stream: &str) -> bool {
        self.owners.as_ref().is_some_and(|keys| {
            lemusync_core::game_ref::owner(keys.iter().map(String::as_str), stream, true)
                == Some(self.key.as_str())
        })
    }
}

/// Stream keys listed in a `game_many_saves` error.
const OWNED_LIST_MAX: usize = 20;

impl Engine {
    /// Test-only: shortens the renew, lease-poll and quiet-period intervals of `play`.
    #[cfg(any(test, feature = "failpoints"))]
    pub fn set_play_timings(&mut self, renew: Duration, poll: Duration, quiet: Duration) {
        self.play_timings = Timings { renew, poll, quiet };
    }

    /// Launcher mode over every save stream the game owns (D59): pull each (a conflict asks
    /// `prompt`), take every lease (held elsewhere asks `prompt` once; all or nothing),
    /// launch `launch_argv` + `extra` once, renew while it runs, then wait the quiet period,
    /// sync the game's streams again (streams made during play included) and release every
    /// lease. Cemu and any game named by a stream key: a set of one.
    ///
    /// # Errors
    /// `EmulatorRunning` if the emulator is already open (I3); `Usage` for an unknown player,
    /// a mapping or install that is missing, or `TakeOver` of a live lease; launch, storage
    /// and file errors. Every lease taken is released before any error returns, and on drop
    /// ([`LeaseGuard`]). After exit, a stream that fails to upload is an `upload_failed`
    /// warning with `done: false`; only when every upload failed is the first error returned.
    pub async fn play(
        &mut self,
        player: &str,
        emulator: &str,
        game: &str,
        extra: &[OsString],
        prompt: &dyn PlayPrompt,
        launcher: &dyn Launcher,
    ) -> Result<PlayReport, EngineError> {
        let owned = self.owned_streams(player, emulator, game).await?;
        let (_, pid) = self.stream_for(player, emulator, &owned.key).await?;
        let config = crate::repo_config::load(self.repo_ref()?, &self.state)
            .await?
            .config;
        let account = config
            .account_of(self.device_id(), pid, emulator)
            .ok_or_else(|| EngineError::Usage(format!("not_mapped:{emulator}")))?
            .to_owned();
        let (profile, install, _) = self
            .installs()?
            .into_iter()
            .find(|(p, _, _)| p.id == emulator)
            .ok_or_else(|| EngineError::Usage(format!("no_install:{emulator}")))?;
        let names = process_names(&profile);
        if self.env.processes.running(&names) {
            return Err(EngineError::EmulatorRunning(profile.name.clone()));
        }
        let quiet = if crate::games::stream_prefix(emulator) {
            self.quiet_dirs(emulator, &account, &owned, &install.saves_root)?
        } else {
            vec![save_folder(&profile, &install, &owned.key, &account)?.dir]
        };
        let mut argv = self.launch_argv(emulator, &owned.key, &account)?;
        argv.extend(extra.iter().cloned());
        let mut warnings = Vec::new();

        prompt.event(PlayEvent::Pulling);
        let mut pulled =
            Box::pin(self.pull_all(pid, player, emulator, &owned.streams, prompt, &mut warnings))
                .await?;

        let mut streams = Vec::with_capacity(owned.streams.len());
        for game in &owned.streams {
            streams.push((
                self.stream_for(player, emulator, game).await?.0,
                game.as_str(),
            ));
        }
        let (mut guard, lease, waited) = self
            .take_leases(&streams, pid, prompt, &mut warnings)
            .await?;
        if waited {
            // The holder may have uploaded while this device waited: start from its save.
            match Box::pin(self.pull_all(
                pid,
                player,
                emulator,
                &owned.streams,
                prompt,
                &mut warnings,
            ))
            .await
            {
                Ok(again) => pulled = again,
                Err(e) => {
                    self.release_all(guard.take(), &mut warnings).await;
                    return Err(e);
                }
            }
        }
        let session = Box::pin(self.session(
            guard.handles().to_vec(),
            &argv,
            &names,
            &quiet,
            launcher,
            prompt,
            &mut warnings,
        ))
        .await;
        // Step 6 before step 7: whoever waits for the lease must find this upload (D60).
        let done = match session {
            Ok(ran) => {
                let uploaded = Box::pin(self.upload_after(
                    pid,
                    player,
                    emulator,
                    &account,
                    &owned,
                    &mut warnings,
                ))
                .await;
                uploaded.map(|u| (ran, u))
            }
            Err(e) => Err(e),
        };
        self.release_all(guard.take(), &mut warnings).await;
        let ((exit_code, renewals), uploaded) = done?;
        Ok(PlayReport {
            api_version: API_VERSION,
            pulled: summary(&owned.key, player, emulator, &account, &pulled),
            exit_code,
            uploaded: summary(&owned.key, player, emulator, &account, &uploaded),
            lease,
            renewals,
            pulled_streams: pulled,
            uploaded_streams: uploaded,
            warnings,
        })
    }

    /// Step 6 over every stream after exit. Each stream on its own: one failure leaves the
    /// others' uploads done (B3); a failed one is an `upload_failed` warning and a `done:
    /// false` report, and keeps its files and base, so the next sync uploads it.
    ///
    /// # Errors
    /// The first error, only when every upload failed.
    async fn upload_all(
        &mut self,
        pid: lemusync_core::PlayerId,
        player: &str,
        emulator: &str,
        account: &str,
        games: &[String],
        warnings: &mut Vec<Warning>,
    ) -> Result<Vec<StreamReport>, EngineError> {
        let mut uploaded = Vec::with_capacity(games.len());
        let mut first_err = None;
        let mut any_ok = false;
        for game in games {
            match self.sync_one(pid, emulator, game, warnings).await {
                Ok(r) => {
                    any_ok = true;
                    uploaded.push(r);
                }
                Err(e) => {
                    warnings.push(Warning {
                        code: WarningCode::UploadFailed,
                        detail: format!("{game}: {}", e.code()),
                    });
                    uploaded.push(StreamReport {
                        player: player.to_owned(),
                        emulator: emulator.to_owned(),
                        game: game.clone(),
                        account: Some(account.to_owned()),
                        action: StreamAction::Nothing,
                        version: None,
                        heads: vec![],
                        done: false,
                        files: 0,
                        bytes: 0,
                    });
                    first_err.get_or_insert(e);
                }
            }
        }
        // Every upload failed: the error, as before D59. Otherwise the report names each.
        match (first_err, any_ok) {
            (Some(e), false) => Err(e),
            _ => Ok(uploaded),
        }
    }

    /// Step 2 over every stream, in order.
    async fn pull_all(
        &mut self,
        pid: lemusync_core::PlayerId,
        player: &str,
        emulator: &str,
        games: &[String],
        prompt: &dyn PlayPrompt,
        warnings: &mut Vec<Warning>,
    ) -> Result<Vec<StreamReport>, EngineError> {
        let mut pulled = Vec::with_capacity(games.len());
        for game in games {
            pulled.push(
                self.pull_one(pid, player, emulator, game, prompt, warnings)
                    .await?,
            );
        }
        Ok(pulled)
    }

    /// The folders the quiet period watches for a `stream_prefix` game: the region folder of
    /// each of its saves (the parent of the card folder), plus the one its disc key names
    /// ([`region_dir`]), so a first save there is waited for too. The whole saves root when
    /// none is known.
    ///
    /// # Errors
    /// `Config` for a broken bundled profile; `Io` while discovering saves.
    fn quiet_dirs(
        &self,
        emulator: &str,
        account: &str,
        owned: &Owned,
        root: &Path,
    ) -> Result<Vec<PathBuf>, EngineError> {
        let mut dirs: Vec<PathBuf> = self
            .saves_of(emulator)?
            .into_iter()
            .filter(|s| {
                s.account == account && {
                    let g = s.game.to_lowercase();
                    owned.streams.contains(&g) || owned.owns(&g)
                }
            })
            .filter_map(|s| s.path.parent().map(Path::to_path_buf))
            .collect();
        if let Some(region) = region_dir(&owned.key) {
            dirs.push(root.join(region));
        }
        dirs.sort();
        dirs.dedup();
        if dirs.is_empty() {
            dirs.push(root.to_path_buf());
        }
        Ok(dirs)
    }

    /// Step 2 for one stream: sync it; a conflict asks `prompt` for a head to keep.
    async fn pull_one(
        &mut self,
        pid: lemusync_core::PlayerId,
        player: &str,
        emulator: &str,
        game: &str,
        prompt: &dyn PlayPrompt,
        warnings: &mut Vec<Warning>,
    ) -> Result<StreamReport, EngineError> {
        let mut pulled = self.sync_one(pid, emulator, game, warnings).await?;
        if is_conflict(&pulled) {
            let (conflicts, w) = self.conflicts().await?;
            warnings.extend(w);
            let ours = conflicts
                .iter()
                .find(|c| c.player == player && c.emulator == emulator && c.game == game);
            let keep = match ours {
                Some(c) => prompt.conflict(c)?,
                None => None,
            };
            if let Some(keep) = keep {
                let (r, w) = self.resolve(player, emulator, game, keep).await?;
                warnings.extend(w);
                pulled = r;
            }
        }
        Ok(pulled)
    }

    /// Step 3 over every stream, in order. A lease held elsewhere asks `prompt` once per
    /// round: wait releases what this round took and starts over after the poll interval;
    /// play anyway keeps the leases taken and plays the held streams without (a
    /// `played_without_lease` warning each); take over retries a stale one. A refusal (`Err`)
    /// or a take over of a live lease releases every lease taken, so nothing is kept. The
    /// leases taken are held in a [`LeaseGuard`], so a dropped `play` still releases them.
    /// The `bool` is true when a wait round ran (the caller pulls again).
    ///
    /// # Errors
    /// The prompt's error, `Usage("lease_live")`, storage errors; no lease kept on any.
    async fn take_leases(
        &mut self,
        streams: &[(StreamId, &str)],
        pid: lemusync_core::PlayerId,
        prompt: &dyn PlayPrompt,
        warnings: &mut Vec<Warning>,
    ) -> Result<(LeaseGuard, PlayLease, bool), EngineError> {
        let mut guard = self.lease_guard().await?;
        let mut waited = false;
        'round: loop {
            let mut anyway = false;
            let mut took_over = false;
            for (stream, game) in streams {
                let mut takeover = false;
                loop {
                    let got = match self.lease_acquire(*stream, pid, takeover).await {
                        Ok((got, w)) => {
                            warnings.extend(w);
                            got
                        }
                        Err(e) => {
                            self.release_all(guard.take(), warnings).await;
                            return Err(e);
                        }
                    };
                    let (device_name, renewed_at_ms, stale) = match got {
                        Acquire::Ours(h) => {
                            guard.push(h);
                            took_over |= takeover;
                            break;
                        }
                        Acquire::HeldElsewhere {
                            device_name,
                            renewed_at_ms,
                            stale,
                            ..
                        } => (device_name, renewed_at_ms, stale),
                    };
                    if !anyway {
                        let ago = self.lease_now().saturating_sub(renewed_at_ms).max(0) / 1000;
                        match prompt.lease_held(&device_name, ago.unsigned_abs(), stale) {
                            Ok(LeaseChoice::Wait) => {
                                self.release_all(guard.take(), warnings).await;
                                prompt.event(PlayEvent::WaitingForLease);
                                tokio::time::sleep(self.play_timings.poll).await;
                                waited = true;
                                continue 'round;
                            }
                            Ok(LeaseChoice::PlayAnyway) => anyway = true,
                            Ok(LeaseChoice::TakeOver) if stale => {
                                takeover = true;
                                continue;
                            }
                            refused => {
                                self.release_all(guard.take(), warnings).await;
                                return Err(match refused {
                                    Err(e) => e,
                                    Ok(_) => EngineError::Usage("lease_live".into()),
                                });
                            }
                        }
                    }
                    warnings.push(Warning {
                        code: WarningCode::PlayedWithoutLease,
                        detail: (*game).to_owned(),
                    });
                    break;
                }
            }
            let lease = if anyway {
                PlayLease::PlayedAnyway
            } else if took_over {
                PlayLease::TookOver
            } else {
                PlayLease::Held
            };
            return Ok((guard, lease, waited));
        }
    }

    /// Step 6 after exit: the game's streams, plus any it made during play, uploaded.
    ///
    /// # Errors
    /// As [`Self::new_streams`] and `upload_all`.
    async fn upload_after(
        &mut self,
        pid: lemusync_core::PlayerId,
        player: &str,
        emulator: &str,
        account: &str,
        owned: &Owned,
        warnings: &mut Vec<Warning>,
    ) -> Result<Vec<StreamReport>, EngineError> {
        let mut after = owned.streams.clone();
        if owned.owners.is_some() {
            after.extend(self.new_streams(emulator, account, owned)?);
            after.sort();
            after.dedup();
        }
        Box::pin(self.upload_all(pid, player, emulator, account, &after, warnings)).await
    }

    /// Step 7: releases every lease; a failure is a `lease_release_failed` warning each.
    async fn release_all(&mut self, handles: Vec<LeaseHandle>, warnings: &mut Vec<Warning>) {
        for h in handles {
            if let Err(e) = self.lease_release(h).await {
                warnings.push(Warning {
                    code: WarningCode::LeaseReleaseFailed,
                    detail: e.code().to_owned(),
                });
            }
        }
    }

    /// The streams `owned`'s game has on disk now that it didn't have before the session:
    /// files of `account` whose key the game owns (`Owned::owns`).
    ///
    /// # Errors
    /// `Config` for a broken bundled profile; `Io` while discovering saves.
    fn new_streams(
        &self,
        emulator: &str,
        account: &str,
        owned: &Owned,
    ) -> Result<Vec<String>, EngineError> {
        Ok(self
            .saves_of(emulator)?
            .into_iter()
            .filter(|s| !s.orphaned && s.account == account && owned.owns(&s.game))
            .map(|s| s.game.to_lowercase())
            .filter(|g| !owned.streams.contains(g))
            .collect())
    }

    /// The saves discovered now in `emulator`'s set-up install; none without one.
    ///
    /// # Errors
    /// `Config` for a broken bundled profile; `Io` while discovering saves.
    fn saves_of(&self, emulator: &str) -> Result<Vec<SaveFolder>, EngineError> {
        Ok(self
            .installs()?
            .into_iter()
            .find(|(p, i, d)| p.id == emulator && d.is_some() && !i.provisional)
            .and_then(|(_, _, d)| d)
            .map(|d| d.saves)
            .unwrap_or_default())
    }

    /// The one save stream `history`, `restore` and `resolve` work on ([`Engine::owned_streams`]).
    ///
    /// # Errors
    /// `Usage("game_no_save:<emulator>/<game>")` with none, `Usage("game_many_saves:<keys>")`
    /// with several; as [`Engine::owned_streams`].
    pub(crate) async fn game_stream(
        &mut self,
        player: &str,
        emulator: &str,
        game: &str,
    ) -> Result<String, EngineError> {
        let mut owned = self.owned_streams(player, emulator, game).await?;
        match owned.streams.len() {
            1 => Ok(owned.streams.remove(0)),
            0 => Err(EngineError::Usage(format!(
                "game_no_save:{emulator}/{}",
                owned.key
            ))),
            n => {
                let mut shown: Vec<String> =
                    owned.streams.into_iter().take(OWNED_LIST_MAX).collect();
                if n > OWNED_LIST_MAX {
                    shown.push("…".into());
                }
                Err(EngineError::Usage(format!(
                    "game_many_saves:{}",
                    shown.join(", ")
                )))
            }
        }
    }

    /// The save streams a command names. For an emulator whose catalog games own their
    /// streams by key prefix (Dolphin), `game` is one of `player`'s stream keys (that stream
    /// alone), or a catalog key: then every one of `player`'s streams the game owns
    /// (`game_ref::owner`), maybe none. Other emulators: `game` itself.
    ///
    /// # Errors
    /// `unknown_player` and storage errors as [`Engine::stream_for`]; catalog errors.
    async fn owned_streams(
        &mut self,
        player: &str,
        emulator: &str,
        game: &str,
    ) -> Result<Owned, EngineError> {
        let game = game.to_lowercase();
        if !crate::games::stream_prefix(emulator) {
            return Ok(Owned {
                key: game.clone(),
                streams: vec![game],
                owners: None,
            });
        }
        let (_, pid) = self.stream_for(player, emulator, &game).await?;
        let config = crate::repo_config::load(self.repo_ref()?, &self.state)
            .await?
            .config;
        let mut streams: Vec<String> = config
            .games_of(pid)
            .into_iter()
            .filter(|(e, _)| e == emulator)
            .map(|(_, s)| s.to_lowercase())
            .collect();
        streams.sort();
        streams.dedup();
        if streams.contains(&game) {
            return Ok(Owned {
                key: game.clone(),
                streams: vec![game],
                owners: None,
            });
        }
        // A wrong or empty catalog could hand the stream to another game: errors propagate.
        let catalog = self.catalog_for(emulator, &game)?;
        let mut keys: Vec<String> = catalog
            .iter()
            .filter(|g| g.emulator == emulator)
            .map(|g| g.key.clone())
            .collect();
        let key = lemusync_core::game_ref::owner(keys.iter().map(String::as_str), &game, true)
            .unwrap_or(&game)
            .to_owned();
        // `key` competes as a catalog key even when this device doesn't have the game.
        keys.push(key.clone());
        let mut owned = Owned {
            key,
            streams: Vec::new(),
            owners: Some(keys),
        };
        owned.streams = streams.into_iter().filter(|s| owned.owns(s)).collect();
        Ok(owned)
    }

    /// Steps 4–6 up to the quiet period: launch, renew every lease until exit, wait for quiet
    /// files under every folder of `quiet`. Returns the exit code and the number of renewal rounds in which
    /// every lease was renewed.
    #[allow(clippy::too_many_arguments)] // one session's inputs, passed once
    async fn session(
        &mut self,
        mut handles: Vec<LeaseHandle>,
        argv: &[OsString],
        names: &[String],
        quiet: &[PathBuf],
        launcher: &dyn Launcher,
        prompt: &dyn PlayPrompt,
        warnings: &mut Vec<Warning>,
    ) -> Result<(i32, u32), EngineError> {
        // Re-checked after the pull and the lease wait (I3).
        if self.env.processes.running(names) {
            return Err(EngineError::EmulatorRunning(
                names.first().cloned().unwrap_or_default(),
            ));
        }
        let mut child = launcher.spawn(argv)?;
        prompt.event(PlayEvent::Playing);
        let mut wait = tokio::task::spawn_blocking(move || child.wait());
        let renew = self.play_timings.renew;
        let mut ticker = tokio::time::interval_at(tokio::time::Instant::now() + renew, renew);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut renewals = 0u32;
        let exit = loop {
            tokio::select! {
                res = &mut wait => break res,
                _ = ticker.tick() => {
                    if handles.is_empty() {
                        continue;
                    }
                    let mut all = true;
                    for h in &mut handles {
                        if let Err(e) = self.lease_renew(h).await {
                            all = false;
                            warnings.push(Warning {
                                code: WarningCode::LeaseRenewFailed,
                                detail: e.code().to_owned(),
                            });
                        }
                    }
                    if all {
                        renewals += 1;
                    }
                }
            }
        };
        let code = exit.map_err(|e| EngineError::Io(e.to_string()))??;
        prompt.event(PlayEvent::Uploading);
        wait_quiet(quiet, self.play_timings.quiet).await;
        Ok((code, renewals))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_disc_key_names_its_region_folder() {
        assert_eq!(region_dir("01-gz2e"), Some("USA"));
        assert_eq!(region_dir("01-gz2e-gczelda2"), Some("USA"));
        assert_eq!(region_dir("8p-gsap-sonicadv"), Some("EUR"));
        assert_eq!(region_dir("01-galj"), Some("JAP"));
        assert_eq!(region_dir("01-galk"), None, "another region letter");
        assert_eq!(region_dir("101c9400"), None, "no game code");
        assert_eq!(region_dir("01-ga"), None);
    }
}
