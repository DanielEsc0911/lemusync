//! Launcher mode, `lemusync play` (sync-model §Launcher mode): pull, lease, launch, renew while
//! the emulator runs, then quiet period, snapshot, upload, release. One session covers every
//! save stream of the game (D59): one for Cemu, every `.gci` of a Dolphin game.
//!
//! The emulator's blocking `wait` runs on `spawn_blocking` while this task keeps `&mut Engine`
//! and renews the leases on a tokio interval. A failed renewal is a warning and is retried; it
//! never touches the game. Every lease is released on every path after it was taken (D6: a
//! lease left behind by a crash only goes stale). A failed upload after exit leaves the files and the
//! stream's base untouched, so the next sync sees them as changed and uploads them (B3).

use std::ffi::OsString;
use std::path::Path;
use std::time::Duration;

use lemusync_api::{
    API_VERSION, ConflictInfo, PlayEvent, PlayLease, PlayReport, StreamAction, StreamReport,
    Warning, WarningCode,
};
use lemusync_core::lease::RENEW_MS;
use lemusync_core::{StreamId, VersionId};

use crate::discover::save_folder;
use crate::lease::{Acquire, LeaseHandle};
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

/// Waits until no file under `dir` changed for `quiet` (sync-model §Snapshot rules).
async fn wait_quiet(dir: &Path, quiet: Duration) {
    let quiet_ms = i64::try_from(quiet.as_millis()).unwrap_or(i64::MAX);
    loop {
        let now = i64::try_from(now_ms()).unwrap_or(i64::MAX);
        let left = quiet_ms.saturating_sub(now.saturating_sub(newest_mtime(dir)));
        if left <= 0 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(left.unsigned_abs())).await;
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
    /// and file errors. Every lease taken is released before any error returns.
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
        // New `.gci` files may land in any region folder: watch the whole card root.
        let quiet = if crate::games::stream_prefix(emulator) {
            install.saves_root.clone()
        } else {
            save_folder(&profile, &install, &owned.key, &account)?.dir
        };
        let mut argv = self.launch_argv(emulator, &owned.key, &account)?;
        argv.extend(extra.iter().cloned());
        let mut warnings = Vec::new();

        prompt.event(PlayEvent::Pulling);
        let mut pulled = Vec::with_capacity(owned.streams.len());
        for game in &owned.streams {
            pulled.push(
                self.pull_one(pid, player, emulator, game, prompt, &mut warnings)
                    .await?,
            );
        }

        let mut streams = Vec::with_capacity(owned.streams.len());
        for game in &owned.streams {
            streams.push(self.stream_for(player, emulator, game).await?.0);
        }
        let (handles, lease) = self
            .take_leases(&streams, pid, prompt, &mut warnings)
            .await?;
        let session = self
            .session(
                handles.clone(),
                &argv,
                &names,
                &quiet,
                launcher,
                prompt,
                &mut warnings,
            )
            .await;
        self.release_all(handles, &mut warnings).await;
        let (exit_code, renewals) = session?;

        let mut after = owned.streams.clone();
        if owned.owners.is_some() {
            after.extend(self.new_streams(emulator, &account, &owned)?);
            after.sort();
            after.dedup();
        }
        let mut uploaded = Vec::with_capacity(after.len());
        let mut first_err = None;
        for game in &after {
            // Each stream on its own: one failure leaves the others' uploads done (B3).
            match self.sync_one(pid, emulator, game, &mut warnings).await {
                Ok(r) => uploaded.push(r),
                Err(e) => {
                    first_err.get_or_insert(e);
                }
            }
        }
        if let Some(e) = first_err {
            return Err(e);
        }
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
    /// play anyway keeps the leases taken and plays the held streams without; take over
    /// retries a stale one. A refusal (`Err`) or a take over of a live lease releases every
    /// lease taken, so nothing is kept.
    ///
    /// # Errors
    /// The prompt's error, `Usage("lease_live")`, storage errors; no lease kept on any.
    async fn take_leases(
        &mut self,
        streams: &[StreamId],
        pid: lemusync_core::PlayerId,
        prompt: &dyn PlayPrompt,
        warnings: &mut Vec<Warning>,
    ) -> Result<(Vec<LeaseHandle>, PlayLease), EngineError> {
        let mut handles: Vec<LeaseHandle> = Vec::new();
        'round: loop {
            let mut anyway = false;
            let mut took_over = false;
            for stream in streams {
                let mut takeover = false;
                loop {
                    let got = match self.lease_acquire(*stream, pid, takeover).await {
                        Ok((got, w)) => {
                            warnings.extend(w);
                            got
                        }
                        Err(e) => {
                            self.release_all(std::mem::take(&mut handles), warnings)
                                .await;
                            return Err(e);
                        }
                    };
                    let (device_name, renewed_at_ms, stale) = match got {
                        Acquire::Ours(h) => {
                            handles.push(h);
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
                    if anyway {
                        break;
                    }
                    let ago = self.lease_now().saturating_sub(renewed_at_ms).max(0) / 1000;
                    let choice = prompt.lease_held(&device_name, ago.unsigned_abs(), stale);
                    match choice {
                        Ok(LeaseChoice::Wait) => {
                            self.release_all(std::mem::take(&mut handles), warnings)
                                .await;
                            prompt.event(PlayEvent::WaitingForLease);
                            tokio::time::sleep(self.play_timings.poll).await;
                            continue 'round;
                        }
                        Ok(LeaseChoice::PlayAnyway) => {
                            anyway = true;
                            break;
                        }
                        Ok(LeaseChoice::TakeOver) if stale => takeover = true,
                        refused => {
                            self.release_all(std::mem::take(&mut handles), warnings)
                                .await;
                            return Err(match refused {
                                Err(e) => e,
                                Ok(_) => EngineError::Usage("lease_live".into()),
                            });
                        }
                    }
                }
            }
            let lease = if anyway {
                PlayLease::PlayedAnyway
            } else if took_over {
                PlayLease::TookOver
            } else {
                PlayLease::Held
            };
            return Ok((handles, lease));
        }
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
        let saves = self
            .installs()?
            .into_iter()
            .find(|(p, i, d)| p.id == emulator && d.is_some() && !i.provisional)
            .and_then(|(_, _, d)| d)
            .map(|d| d.saves)
            .unwrap_or_default();
        Ok(saves
            .into_iter()
            .filter(|s| !s.orphaned && s.account == account && owned.owns(&s.game))
            .map(|s| s.game.to_lowercase())
            .filter(|g| !owned.streams.contains(g))
            .collect())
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
    /// files under `quiet`. Returns the exit code and the number of renewal rounds in which
    /// every lease was renewed.
    #[allow(clippy::too_many_arguments)] // one session's inputs, passed once
    async fn session(
        &mut self,
        mut handles: Vec<LeaseHandle>,
        argv: &[OsString],
        names: &[String],
        quiet: &Path,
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
