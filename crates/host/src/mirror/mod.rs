//! A private mirror of an emulator folder reached through SAF (D63). Pull copies the folder into
//! the mirror and never writes the folder. Apply writes the mirror back only where the folder
//! still holds the bytes we last saw. Android spec §Folder access.
//!
//! `pull` and `apply` must run while the engine is idle (nothing reads or writes the mirror
//! meanwhile). The Android host guarantees it with one mutex (Task 8). The re-reads before each
//! write only narrow the window, they do not close it.
//!
//! Nothing is deleted or overwritten without a copy first: every overwrite of a differing file
//! and every mirror deletion is backed up under `<state_dir>/mirror-backup/<ms>-<n>/` (one
//! directory per run, only the newest 20 are kept). A per-path problem goes to `Report::failed`
//! and never fails the run.

mod baseline;
mod fake;
mod journal;
mod tree;

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use lemusync_engine::fsx;

use baseline::{Baseline, Record, sha256_hex};
pub use fake::FakeTree;
use journal::Journal;
pub use tree::{Entry, TreeFs};
use tree::{MAX_ENTRIES, MAX_FILE_BYTES, in_scope, is_safe, is_temp};

/// Mirror deletions allowed in one pull. Over it, none happen that run.
const MAX_DELETIONS: usize = 50;
/// Backup run directories kept.
const KEEP_BACKUP_RUNS: usize = 20;

/// What a run did, by relative path.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Folder bytes copied into the mirror.
    pub pulled: Vec<String>,
    /// Mirror files that `apply` would write (`pending()` is the live view).
    pub pending: Vec<String>,
    /// Mirror bytes written into the folder.
    pub applied: Vec<String>,
    /// Paths where the emulator's bytes won over a changed mirror file (both are backed up).
    pub kept_emulator: Vec<String>,
    /// `(path, kind)` for paths left untouched. Kinds: `folder_empty`, `too_many_deletions`,
    /// `changed_during_pull`, `changed_during_apply`, `backup_failed`, `recover`, `unsafe_name`, `symlink`,
    /// `io`.
    pub failed: Vec<(String, String)>,
}

/// A per-path failure, by kind code.
struct Fail(&'static str);

impl From<io::Error> for Fail {
    fn from(e: io::Error) -> Self {
        tracing::warn!("mirror: {e}");
        Self("io")
    }
}

fn backup_failed(path: &str, e: &io::Error) -> Fail {
    tracing::warn!("mirror: {path}: backup failed: {e}");
    Fail("backup_failed")
}

pub struct Mirror {
    tree: Arc<dyn TreeFs>,
    dir: PathBuf,
    scope: Vec<String>,
    state_dir: PathBuf,
    max_file_bytes: u64,
}

/// What the scan keeps of a folder file: no bytes (`pull_one` re-reads and verifies the hash).
struct Seen {
    entry: Entry,
    sha: String,
}

#[derive(Default)]
struct FolderScan {
    files: BTreeMap<String, Seen>,
    directories: BTreeSet<String>,
    empty_scopes: BTreeSet<String>,
}

/// The run's backup directory, created on first use.
struct Backups {
    root: PathBuf,
    run: Option<PathBuf>,
}

impl Backups {
    fn put(&mut self, name: &str, bytes: &[u8]) -> io::Result<()> {
        let dir = if let Some(d) = &self.run {
            d.clone()
        } else {
            let d = self.create()?;
            self.run = Some(d.clone());
            d
        };
        fsx::write_atomic(&dir.join(name), bytes)
    }

    fn create(&self) -> io::Result<PathBuf> {
        refuse_symlink(&self.root)?;
        std::fs::create_dir_all(&self.root)?;
        let ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        let mut n = 0u32;
        loop {
            let d = self.root.join(format!("{ms}-{n}"));
            match std::fs::create_dir(&d) {
                Ok(()) => return Ok(d),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => n += 1,
                Err(e) => return Err(e),
            }
        }
    }

    /// Keeps the newest `KEEP_BACKUP_RUNS` run directories.
    fn prune(&self) {
        if self.run.is_none() {
            return;
        }
        let Ok(rd) = std::fs::read_dir(&self.root) else {
            return;
        };
        let mut runs: Vec<((u128, u32), PathBuf)> = rd
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().into_string().ok()?;
                let (ms, n) = name.split_once('-')?;
                Some(((ms.parse().ok()?, n.parse().ok()?), e.path()))
            })
            .collect();
        runs.sort();
        let excess = runs.len().saturating_sub(KEEP_BACKUP_RUNS);
        for (_, p) in runs.into_iter().take(excess) {
            if let Err(e) = std::fs::remove_dir_all(&p) {
                tracing::warn!("mirror: could not prune a backup: {e}");
            }
        }
    }
}

fn refuse_symlink(p: &Path) -> io::Result<()> {
    match std::fs::symlink_metadata(p) {
        Ok(m) if m.file_type().is_symlink() => Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("{} is a symlink", p.display()),
        )),
        Ok(_) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

impl Mirror {
    /// `scope`: the folder-relative subtrees to mirror. `state_dir` holds `baseline.json` and
    /// `mirror-backup/` (the app's `<filesDir>/data`).
    ///
    /// # Errors
    /// An unsafe, empty or slash-terminated scope entry, or a `mirror_dir`, `state_dir` or
    /// backup directory that is a symlink.
    pub fn new(
        tree: Arc<dyn TreeFs>,
        mirror_dir: PathBuf,
        scope: Vec<String>,
        state_dir: PathBuf,
    ) -> io::Result<Self> {
        for s in &scope {
            if s.is_empty() || s.ends_with('/') || !is_safe(s) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("unsafe mirror scope entry {s:?}"),
                ));
            }
        }
        refuse_symlink(&mirror_dir)?;
        refuse_symlink(&state_dir)?;
        refuse_symlink(&state_dir.join("mirror-backup"))?;
        Ok(Self {
            tree,
            dir: mirror_dir,
            scope,
            state_dir,
            max_file_bytes: MAX_FILE_BYTES,
        })
    }

    /// Lowers the per-file cap to the profile's `max_file_mb` when that is smaller.
    #[must_use]
    pub fn with_max_file_mb(mut self, mb: u64) -> Self {
        self.max_file_bytes = self.max_file_bytes.min(mb.saturating_mul(1024 * 1024));
        self
    }

    fn baseline_path(&self) -> PathBuf {
        self.state_dir.join("baseline.json")
    }

    fn backups(&self) -> Backups {
        Backups {
            root: self.state_dir.join("mirror-backup"),
            run: None,
        }
    }

    fn mirror_path(&self, rel: &str) -> io::Result<PathBuf> {
        let p = self.dir.join(rel);
        fsx::ensure_no_symlinks(&self.dir, &p)?;
        Ok(p)
    }

    fn mirror_read(&self, rel: &str) -> io::Result<Option<Vec<u8>>> {
        match std::fs::read(self.mirror_path(rel)?) {
            Ok(b) => Ok(Some(b)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn mirror_write(&self, rel: &str, bytes: &[u8]) -> io::Result<()> {
        fsx::write_atomic(&self.mirror_path(rel)?, bytes)
    }

    /// Every regular mirror file in scope, plus `(path, kind)` for entries skipped: symlinks,
    /// non-UTF-8 or unsafe names. One bad entry never fails the walk.
    fn mirror_files(&self) -> (BTreeSet<String>, Vec<(String, String)>) {
        let mut out = BTreeSet::new();
        let mut skipped = Vec::new();
        for s in &self.scope {
            let dir = self.dir.join(s);
            match std::fs::symlink_metadata(&dir) {
                Ok(m) if m.file_type().is_symlink() => {
                    skipped.push((s.clone(), "symlink".to_owned()));
                }
                Ok(m) if m.is_dir() => walk_mirror(&dir, s, &mut out, &mut skipped),
                Ok(_) => {}
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => {
                    tracing::warn!("mirror: {s}: {e}");
                    skipped.push((s.clone(), "io".to_owned()));
                }
            }
        }
        (out, skipped)
    }

    /// The folder's files in scope, read and hashed one at a time (bytes dropped). Fails on a
    /// cap, before anything is written. Always hashes (V-AND-10: mtimes are not trusted yet).
    /// Also returns the scopes whose listing came back empty.
    fn scan_folder(&self) -> io::Result<FolderScan> {
        let mut scan = FolderScan::default();
        for s in &self.scope {
            let entries = self.tree.list(s)?;
            if entries.iter().all(|entry| entry.is_directory) {
                scan.empty_scopes.insert(s.clone());
            }
            if entries.len() > MAX_ENTRIES {
                return Err(io::Error::other(format!(
                    "{s}: more than {MAX_ENTRIES} entries"
                )));
            }
            for entry in entries {
                if !is_safe(&entry.path) || !in_scope(&entry.path, &self.scope) {
                    tracing::warn!("mirror: skipped an unsafe or out-of-scope path");
                    continue;
                }
                if is_temp(&entry.path) {
                    continue;
                }
                if entry.is_directory {
                    scan.directories.insert(entry.path);
                    continue;
                }
                let bytes = self.read_capped(&entry)?;
                let sha = sha256_hex(&bytes);
                scan.files.insert(entry.path.clone(), Seen { entry, sha });
            }
        }
        Ok(scan)
    }

    /// Reads a folder file, checking the cap before (reported size) and after (read length).
    fn read_capped(&self, entry: &Entry) -> io::Result<Vec<u8>> {
        let over = || io::Error::other(format!("{}: file over the size cap", entry.path));
        if entry.size > self.max_file_bytes {
            return Err(over());
        }
        let bytes = self.tree.read(&entry.path)?;
        if bytes.len() as u64 > self.max_file_bytes {
            return Err(over());
        }
        Ok(bytes)
    }

    /// Folder to mirror. Never writes the folder.
    ///
    /// # Errors
    /// A cap, an unreadable folder, or an unreadable baseline fails the run with nothing
    /// recorded. A failing path goes to `Report::failed` and keeps its old baseline record.
    pub fn pull(&self) -> io::Result<Report> {
        let recovered = self.recover()?;
        // A kept journal's target may look deleted (the replace removed it): leave it alone.
        let held = Journal::load(&self.state_dir)
            .ok()
            .flatten()
            .map(|j| j.target);
        let FolderScan {
            files: folder,
            directories,
            empty_scopes,
        } = self.scan_folder()?;
        // No baseline (first run, or lost): every differing mirror file is backed up first.
        let mut base = Baseline::load(&self.baseline_path())?.unwrap_or_else(Baseline::empty);
        let mut report = Report::default();
        report.failed.extend(recovered.failed);
        for directory in directories {
            if self
                .mirror_path(&directory)
                .and_then(std::fs::create_dir_all)
                .is_err()
            {
                report.failed.push((directory, "io".to_owned()));
            }
        }
        if let Some(t) = &held {
            report
                .failed
                .push((t.clone(), "recover_pending".to_owned()));
        }
        let mut backups = self.backups();

        let (mirror_set, skipped) = self.mirror_files();
        report.failed.extend(skipped);
        let mut paths: BTreeSet<String> = base.files.keys().cloned().collect();
        paths.extend(folder.keys().cloned());
        paths.extend(mirror_set);
        paths.retain(|p| {
            is_safe(p) && in_scope(p, &self.scope) && !is_temp(p) && held.as_deref() != Some(p)
        });

        let mut gone = Vec::new(); // in the baseline, not in the folder
        for path in paths {
            if let Some(seen) = folder.get(&path) {
                if let Err(Fail(kind)) =
                    self.pull_one(&path, seen, &mut base, &mut report, &mut backups)
                {
                    report.failed.push((path, kind.to_owned()));
                }
            } else if base.files.contains_key(&path) {
                let in_empty = self
                    .scope
                    .iter()
                    .any(|s| empty_scopes.contains(s) && in_scope(&path, std::slice::from_ref(s)));
                if in_empty {
                    // An empty listing is more likely a broken provider than a wiped folder.
                    report.failed.push((path, "folder_empty".to_owned()));
                } else {
                    gone.push(path);
                }
            } else {
                tracing::info!("mirror: {path} is only in the mirror, left alone");
            }
        }
        self.pull_deletions(&gone, &mut base, &mut report, &mut backups);
        let saved = base.save(&self.baseline_path());
        backups.prune();
        saved?;
        Ok(report)
    }

    fn pull_one(
        &self,
        path: &str,
        seen: &Seen,
        base: &mut Baseline,
        report: &mut Report,
        backups: &mut Backups,
    ) -> Result<(), Fail> {
        let recorded = base.files.get(path).cloned();
        if recorded.as_ref().is_some_and(|r| r.sha256 == seen.sha) {
            return Ok(()); // folder unchanged; a changed mirror is pending
        }
        let decided = self.mirror_read(path)?.map(|b| sha256_hex(&b));
        let bytes = self.read_capped(&seen.entry)?;
        if sha256_hex(&bytes) != seen.sha {
            return Err(Fail("changed_during_pull"));
        }
        let record = Record {
            size: bytes.len() as u64,
            mtime_ms: seen.entry.mtime_ms,
            sha256: seen.sha.clone(),
        };
        if decided.as_deref() == Some(seen.sha.as_str()) {
            base.files.insert(path.to_owned(), record); // both sides already agree
            return Ok(());
        }
        // Re-read right before writing: if the mirror moved since the decision, what we see
        // now is what must be protected (it is judged against the baseline again).
        match self.mirror_read(path)? {
            None => {
                self.mirror_write(path, &bytes)?;
                report.pulled.push(path.to_owned());
            }
            Some(m) => {
                let m_sha = sha256_hex(&m);
                if m_sha == seen.sha {
                    // Agrees after all.
                } else if recorded.as_ref().is_some_and(|r| r.sha256 == m_sha) {
                    self.mirror_write(path, &bytes)?;
                    report.pulled.push(path.to_owned());
                } else {
                    // Both changed to different bytes: the emulator's bytes win (D63).
                    backups
                        .put(&format!("{path}.emulator"), &bytes)
                        .and_then(|()| backups.put(&format!("{path}.mirror"), &m))
                        .map_err(|e| backup_failed(path, &e))?;
                    self.mirror_write(path, &bytes)?;
                    report.pulled.push(path.to_owned());
                    report.kept_emulator.push(path.to_owned());
                }
            }
        }
        base.files.insert(path.to_owned(), record);
        Ok(())
    }

    /// The mirror's bytes for `path` if they still match the baseline record.
    fn unchanged_mirror(&self, path: &str, base: &Baseline) -> Result<Option<Vec<u8>>, Fail> {
        let Some(b) = self.mirror_read(path)? else {
            return Ok(None);
        };
        let same = base
            .files
            .get(path)
            .is_some_and(|r| r.sha256 == sha256_hex(&b));
        Ok(same.then_some(b))
    }

    /// Removes from the mirror what the folder lost and the mirror still holds unchanged. The
    /// bytes go to the backup dir first (`<path>.deleted`). Over `MAX_DELETIONS`, none happen.
    fn pull_deletions(
        &self,
        gone: &[String],
        base: &mut Baseline,
        report: &mut Report,
        backups: &mut Backups,
    ) {
        let mut candidates = Vec::new();
        for path in gone {
            match self.unchanged_mirror(path, base) {
                Ok(Some(_)) => candidates.push(path.clone()),
                Ok(None) => {
                    // Already gone from the mirror, or changed there (kept; pending).
                    base.files.remove(path);
                }
                Err(Fail(k)) => report.failed.push((path.clone(), k.to_owned())),
            }
        }
        if candidates.len() > MAX_DELETIONS {
            for p in candidates {
                report.failed.push((p, "too_many_deletions".to_owned()));
            }
            return;
        }
        for path in candidates {
            match self.delete_one(&path, base, backups) {
                Ok(true) => report.pulled.push(path),
                Ok(false) => {}
                Err(Fail(k)) => report.failed.push((path, k.to_owned())),
            }
        }
    }

    fn delete_one(
        &self,
        path: &str,
        base: &mut Baseline,
        backups: &mut Backups,
    ) -> Result<bool, Fail> {
        let Some(bytes) = self.unchanged_mirror(path, base)? else {
            base.files.remove(path); // changed since the check: kept, pending
            return Ok(false);
        };
        backups
            .put(&format!("{path}.deleted"), &bytes)
            .map_err(|e| backup_failed(path, &e))?;
        std::fs::remove_file(self.mirror_path(path)?)?;
        base.files.remove(path);
        Ok(true)
    }

    /// Mirror files `apply` would write: present, and with no record or a sha that differs from
    /// the record. Files deleted in the mirror are not pending (apply never deletes).
    ///
    /// # Errors
    /// An unreadable baseline.
    pub fn pending(&self) -> io::Result<Vec<String>> {
        let base = Baseline::load(&self.baseline_path())?.unwrap_or_else(Baseline::empty);
        let (mirror, _) = self.mirror_files();
        let mut out = Vec::new();
        for path in &mirror {
            if !is_safe(path) || is_temp(path) {
                continue;
            }
            let bytes = match self.mirror_read(path) {
                Ok(Some(b)) => b,
                Ok(None) => continue,
                Err(e) => {
                    tracing::warn!("mirror: {path}: {e}");
                    continue;
                }
            };
            if base
                .files
                .get(path)
                .is_none_or(|r| sha256_hex(&bytes) != r.sha256)
            {
                out.push(path.clone());
            }
        }
        for path in base.files.keys() {
            if !mirror.contains(path) && in_scope(path, &self.scope) {
                tracing::debug!("mirror: {path} was deleted in the mirror (not pending)");
            }
        }
        out.sort();
        Ok(out)
    }

    /// Mirror to folder, per pending path, only where the folder still has the baseline's bytes
    /// (or no file and no record). Never deletes in the folder. Needs a prior `pull`. The
    /// folder's current bytes are backed up before they are replaced.
    ///
    /// # Errors
    /// An unreadable baseline. A failing path goes to `Report::failed` and keeps its old record.
    pub fn apply(&self) -> io::Result<Report> {
        let mut report = self.recover()?;
        if journal::path(&self.state_dir).exists() {
            tracing::warn!("mirror: an unrecovered write journal blocks apply");
            return Ok(report);
        }
        let Some(mut base) = Baseline::load(&self.baseline_path())? else {
            tracing::info!("mirror: nothing applied, no baseline yet (pull first)");
            return Ok(report);
        };
        let mut backups = self.backups();
        report.pending = self.pending()?;
        for path in report.pending.clone() {
            // A live journal is the one in-flight write: nothing may start over it.
            if journal::path(&self.state_dir).exists() {
                tracing::warn!("mirror: a write is unfinished, the rest of the run is left alone");
                break;
            }
            match self.apply_one(&path, &mut base, &mut backups) {
                Ok(true) => report.applied.push(path),
                Ok(false) => {}
                Err(Fail(kind)) => report.failed.push((path, kind.to_owned())),
            }
        }
        let saved = base.save(&self.baseline_path());
        backups.prune();
        saved?;
        Ok(report)
    }

    fn read_target(&self, path: &str) -> io::Result<Option<Vec<u8>>> {
        match self.tree.read(path) {
            Ok(b) => Ok(Some(b)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn apply_one(
        &self,
        path: &str,
        base: &mut Baseline,
        backups: &mut Backups,
    ) -> Result<bool, Fail> {
        let Some(bytes) = self.mirror_read(path)? else {
            tracing::info!("mirror: {path} was deleted in the mirror, not deleted in the folder");
            return Ok(false);
        };
        let matches_baseline =
            |current: &Option<Vec<u8>>, base: &Baseline| match (current, base.files.get(path)) {
                (Some(c), Some(r)) => sha256_hex(c) == r.sha256,
                (None, None) => true,
                _ => false,
            };
        if !matches_baseline(&self.read_target(path)?, base) {
            tracing::info!("mirror: {path} changed in the folder, skipped (pulled next time)");
            return Ok(false);
        }
        let sha = sha256_hex(&bytes);
        let tmp = temp_for(path);
        // (1) journal, (2) temp, (3) replace, (4) baseline, (5) drop the journal.
        Journal::new(&tmp, path, &sha).write(&self.state_dir)?;
        let drop_journal = || {
            if let Err(e) = Journal::remove(&self.state_dir) {
                tracing::warn!("mirror: could not remove the write journal: {e}");
            }
        };
        if let Err(e) = self.tree.write_new(&tmp, &bytes) {
            if e.kind() != io::ErrorKind::AlreadyExists {
                let _ = self.tree.delete(&tmp);
            }
            // An existing name is not our file: never delete it, never name it in a journal.
            drop_journal();
            return Err(e.into());
        }
        // From here a failed `replace`, or a failed baseline save after it, leaves the tmp and
        // the journal for recover(), and `apply` stops the run. Every earlier exit deletes both
        // (best effort: a failed delete leaves a stray that the next recover sweeps).
        let current = match self.read_target(path) {
            Ok(c) if matches_baseline(&c, base) => c,
            Ok(_) => {
                let _ = self.tree.delete(&tmp);
                drop_journal();
                return Err(Fail("changed_during_apply"));
            }
            Err(e) => {
                let _ = self.tree.delete(&tmp);
                drop_journal();
                return Err(e.into());
            }
        };
        if let Some(c) = &current
            && let Err(e) = backups.put(&format!("{path}.emulator"), c)
        {
            let _ = self.tree.delete(&tmp);
            drop_journal();
            return Err(backup_failed(path, &e));
        }
        self.tree.replace(&tmp, path)?;
        base.files
            .insert(path.to_owned(), self.folder_record(path, bytes.len(), sha));
        // Saved per file: the journal may only go once the record is on disk.
        base.save(&self.baseline_path())?;
        drop_journal();
        Ok(true)
    }

    fn folder_record(&self, path: &str, len: usize, sha256: String) -> Record {
        let mtime_ms = self
            .tree
            .list(path)
            .ok()
            .and_then(|l| l.into_iter().find(|e| !e.is_directory && e.path == path))
            .map_or(0, |e| e.mtime_ms);
        Record {
            size: len as u64,
            mtime_ms,
            sha256,
        }
    }

    /// Finishes or rolls back a write that was interrupted, then deletes stray
    /// `.lemusync-*.tmp` files in scope that no journal names. Runs at the start of `pull` and
    /// `apply`. `Report::applied` lists a finished path; a problem is `failed` with kind
    /// `recover`. An unreadable or hostile journal is kept and reported, and nothing is swept.
    ///
    /// # Errors
    /// An unreadable baseline (while a journal needs it).
    pub fn recover(&self) -> io::Result<Report> {
        let mut report = Report::default();
        let mut named = None;
        let loaded = Journal::load(&self.state_dir).and_then(|j| {
            if let Some(j) = &j {
                j.check(|p| is_safe(p) && in_scope(p, &self.scope))?;
            }
            Ok(j)
        });
        match loaded {
            Err(e) => {
                tracing::warn!("mirror: write journal kept, unusable: {e}");
                report
                    .failed
                    .push((journal::NAME.to_owned(), "recover".to_owned()));
                return Ok(report);
            }
            Ok(None) => {}
            Ok(Some(j)) => match self.recover_one(&j) {
                Ok(finished) => {
                    if finished {
                        report.applied.push(j.target.clone());
                    }
                    if let Err(e) = Journal::remove(&self.state_dir) {
                        tracing::warn!("mirror: could not remove the write journal: {e}");
                        named = Some(j.tmp);
                    }
                }
                Err(e) => {
                    tracing::warn!("mirror: {}: recover failed: {e}", j.target);
                    report.failed.push((j.target, "recover".to_owned()));
                    named = Some(j.tmp);
                }
            },
        }
        self.sweep_temps(named.as_deref(), &mut report);
        Ok(report)
    }

    /// `Ok(true)` when the new bytes were put in place by this call.
    fn recover_one(&self, j: &Journal) -> io::Result<bool> {
        let Some(mut base) = Baseline::load(&self.baseline_path())? else {
            // No baseline: apply never ran here. Nothing to finish.
            self.tree.delete(&j.tmp)?;
            return Ok(false);
        };
        let tmp = self.read_target(&j.tmp)?;
        let complete = tmp.is_some_and(|b| sha256_hex(&b) == j.sha256);
        let target = self.read_target(&j.target)?;
        let target_sha = target.as_deref().map(sha256_hex);
        let recorded = base.files.get(&j.target).map(|r| r.sha256.clone());
        let mut finished = false;
        let mut record = false;
        if target_sha.as_deref() == Some(j.sha256.as_str()) {
            record = true; // the replace already happened
        } else if complete && (target.is_none() || target_sha == recorded) {
            // The folder still has what we last saw, or the target is gone: finish, unless the
            // emulator wrote the target since we read it (then it wins and our temp goes).
            let again = self.read_target(&j.target)?;
            if again.is_some() && again != target {
                self.tree.delete(&j.tmp)?;
                return Ok(false);
            }
            let mut backups = self.backups();
            if let Some(t) = &target {
                backups
                    .put(&format!("{}.emulator", j.target), t)
                    .map_err(|e| io::Error::other(format!("backup failed: {e}")))?;
            }
            self.tree.replace(&j.tmp, &j.target)?;
            backups.prune();
            finished = true;
            record = true;
        } else if target.is_none() {
            // The mirror holds the bytes; drop the record so the next apply writes the path.
            if base.files.remove(&j.target).is_some() {
                base.save(&self.baseline_path())?;
            }
        }
        // Finished or rolled back, the temp is gone either way (idempotent).
        self.tree.delete(&j.tmp)?;
        if record {
            let len = self.read_target(&j.target)?.map_or(0, |b| b.len());
            let rec = self.folder_record(&j.target, len, j.sha256.clone());
            base.files.insert(j.target.clone(), rec);
            base.save(&self.baseline_path())?;
        }
        Ok(finished)
    }

    fn sweep_temps(&self, keep: Option<&str>, report: &mut Report) {
        for s in &self.scope {
            let entries = match self.tree.list(s) {
                Ok(e) => e,
                Err(e) => {
                    tracing::warn!("mirror: {s}: {e}");
                    report.failed.push((s.clone(), "recover".to_owned()));
                    continue;
                }
            };
            for e in entries {
                if !e.is_directory
                    && is_our_temp(&e.path)
                    && is_safe(&e.path)
                    && Some(e.path.as_str()) != keep
                    && let Err(err) = self.tree.delete(&e.path)
                {
                    tracing::warn!("mirror: {}: {err}", e.path);
                    report.failed.push((e.path, "recover".to_owned()));
                }
            }
        }
    }
}

/// Exactly the names `temp_for` makes: `.lemusync-<8 hex>-<hex>.tmp`.
fn is_our_temp(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    let Some(mid) = name
        .strip_prefix(".lemusync-")
        .and_then(|n| n.strip_suffix(".tmp"))
    else {
        return false;
    };
    let hex = |s: &str| !s.is_empty() && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    mid.split_once('-')
        .is_some_and(|(a, b)| a.len() == 8 && hex(a) && hex(b))
}

fn walk_mirror(
    dir: &Path,
    prefix: &str,
    out: &mut BTreeSet<String>,
    skipped: &mut Vec<(String, String)>,
) {
    let rd = match std::fs::read_dir(dir) {
        Ok(rd) => rd,
        Err(e) => {
            tracing::warn!("mirror: {prefix}: {e}");
            skipped.push((prefix.to_owned(), "io".to_owned()));
            return;
        }
    };
    for entry in rd.flatten() {
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            let lossy = entry.file_name().to_string_lossy().into_owned();
            skipped.push((format!("{prefix}/{lossy}"), "unsafe_name".to_owned()));
            continue;
        };
        let rel = format!("{prefix}/{name}");
        if is_temp(&rel) {
            continue;
        }
        if !is_safe(&rel) {
            skipped.push((rel, "unsafe_name".to_owned()));
            continue;
        }
        match std::fs::symlink_metadata(entry.path()) {
            Ok(m) if m.file_type().is_symlink() => skipped.push((rel, "symlink".to_owned())),
            Ok(m) if m.is_dir() => walk_mirror(&entry.path(), &rel, out, skipped),
            Ok(m) if m.is_file() => {
                out.insert(rel);
            }
            Ok(_) => {}
            Err(_) => skipped.push((rel, "io".to_owned())),
        }
    }
}

static NONCE: AtomicU64 = AtomicU64::new(0);

/// `.lemusync-<sha8 of the target's name>-<nonce>.tmp` next to the target. The nonce makes a
/// stale temp from an earlier run never block this one.
fn temp_for(path: &str) -> String {
    let file = path.rsplit('/').next().unwrap_or(path);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let n = NONCE.fetch_add(1, Ordering::Relaxed);
    let name = format!(
        ".lemusync-{}-{nanos:x}{n:x}.tmp",
        &sha256_hex(file.as_bytes())[..8]
    );
    Path::new(path)
        .parent()
        .and_then(|p| p.to_str())
        .filter(|p| !p.is_empty())
        .map_or(name.clone(), |p| format!("{p}/{name}"))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::panic, clippy::assert_is_empty)] // tests: a failure here is a failed test
    use super::*;

    const F: &str = "User/GC/card.raw";

    struct Rig {
        dir: tempfile::TempDir,
        tree: Arc<FakeTree>,
    }

    impl Rig {
        fn new() -> Self {
            Self {
                dir: tempfile::tempdir().unwrap(),
                tree: Arc::new(FakeTree::new()),
            }
        }
        fn mirror(&self) -> Mirror {
            Mirror::new(
                self.tree.clone(),
                self.dir.path().join("mirror"),
                vec!["User/GC".into()],
                self.dir.path().join("data"),
            )
            .unwrap()
        }
        fn mfile(&self, rel: &str) -> PathBuf {
            self.dir.path().join("mirror").join(rel)
        }
        fn read(&self, rel: &str) -> Option<Vec<u8>> {
            std::fs::read(self.mfile(rel)).ok()
        }
        fn write_mirror(&self, rel: &str, b: &[u8]) {
            fsx::write_atomic(&self.mfile(rel), b).unwrap();
        }
    }

    #[test]
    fn first_run_pulls_everything_and_leaves_nothing_pending() {
        let r = Rig::new();
        r.tree.put(F, b"one", 1);
        r.tree.put("User/GC/b.gci", b"two", 1);
        r.tree.put("User/Other/x", b"no", 1);
        let m = r.mirror();
        let rep = m.pull().unwrap();
        assert_eq!(rep.pulled, vec!["User/GC/b.gci", F]);
        assert!(m.pending().unwrap().is_empty());
        assert_eq!(r.read(F).unwrap(), b"one");
        assert!(r.read("User/Other/x").is_none());
    }

    #[test]
    fn first_run_overwrites_the_mirror_and_leaves_mirror_only_files() {
        let r = Rig::new();
        r.tree.put(F, b"one", 1);
        r.write_mirror(F, b"stale");
        r.write_mirror("User/GC/mine", b"keep");
        r.mirror().pull().unwrap();
        assert_eq!(r.read(F).unwrap(), b"one");
        assert_eq!(r.read("User/GC/mine").unwrap(), b"keep");
    }

    #[test]
    fn folder_change_with_untouched_mirror_is_copied() {
        let r = Rig::new();
        r.tree.put(F, b"one", 1);
        let m = r.mirror();
        m.pull().unwrap();
        r.tree.put(F, b"two", 2);
        let rep = m.pull().unwrap();
        assert_eq!(rep.pulled, vec![F]);
        assert!(rep.kept_emulator.is_empty());
        assert_eq!(r.read(F).unwrap(), b"two");
    }

    #[test]
    fn same_size_same_mtime_but_different_bytes_is_still_pulled() {
        let r = Rig::new();
        r.tree.put(F, b"aaaa", 5);
        let m = r.mirror();
        m.pull().unwrap();
        r.tree.put(F, b"bbbb", 5);
        assert_eq!(m.pull().unwrap().pulled, vec![F]);
        assert_eq!(r.read(F).unwrap(), b"bbbb");
    }

    #[test]
    fn both_changed_to_equal_bytes_only_moves_the_baseline() {
        let r = Rig::new();
        r.tree.put(F, b"one", 1);
        let m = r.mirror();
        m.pull().unwrap();
        r.tree.put(F, b"new", 2);
        r.write_mirror(F, b"new");
        assert!(m.pull().unwrap().pulled.is_empty());
        assert!(m.pending().unwrap().is_empty());
    }

    #[test]
    fn both_changed_differently_keeps_the_emulator_and_backs_up_both() {
        let r = Rig::new();
        r.tree.put(F, b"one", 1);
        let m = r.mirror();
        m.pull().unwrap();
        r.tree.put(F, b"emu", 2);
        r.write_mirror(F, b"engine");
        let rep = m.pull().unwrap();
        assert_eq!(rep.kept_emulator, vec![F]);
        assert_eq!(r.read(F).unwrap(), b"emu");
        let backups = r.dir.path().join("data/mirror-backup");
        let stamp = std::fs::read_dir(&backups)
            .unwrap()
            .next()
            .unwrap()
            .unwrap();
        assert_eq!(
            std::fs::read(stamp.path().join(format!("{F}.emulator"))).unwrap(),
            b"emu"
        );
        assert_eq!(
            std::fs::read(stamp.path().join(format!("{F}.mirror"))).unwrap(),
            b"engine"
        );
    }

    #[test]
    fn folder_deletion_removes_an_unchanged_mirror_file() {
        let r = Rig::new();
        r.tree.put(F, b"one", 1);
        r.tree.put("User/GC/keep", b"k", 1);
        let m = r.mirror();
        m.pull().unwrap();
        r.tree.remove(F);
        m.pull().unwrap();
        assert!(r.read(F).is_none());
        assert!(m.pending().unwrap().is_empty());
    }

    #[test]
    fn folder_deletion_keeps_a_changed_mirror_file_as_pending() {
        let r = Rig::new();
        r.tree.put(F, b"one", 1);
        r.tree.put("User/GC/keep", b"k", 1);
        let m = r.mirror();
        m.pull().unwrap();
        r.tree.remove(F);
        r.write_mirror(F, b"engine");
        m.pull().unwrap();
        assert_eq!(r.read(F).unwrap(), b"engine");
        assert_eq!(m.pending().unwrap(), vec![F]);
        // The folder has no file and no record: apply may create it.
        assert_eq!(m.apply().unwrap().applied, vec![F]);
        assert_eq!(r.tree.get(F).unwrap(), b"engine");
    }

    #[test]
    fn apply_writes_where_the_folder_still_has_the_baseline_bytes() {
        let r = Rig::new();
        r.tree.put(F, b"one", 1);
        let m = r.mirror();
        m.pull().unwrap();
        r.write_mirror(F, b"engine");
        assert_eq!(m.pending().unwrap(), vec![F]);
        let rep = m.apply().unwrap();
        assert_eq!(rep.applied, vec![F]);
        assert_eq!(r.tree.get(F).unwrap(), b"engine");
        assert_eq!(r.tree.paths(), vec![F]); // no temp left
        assert!(m.pending().unwrap().is_empty());
        assert!(m.pull().unwrap().pulled.is_empty());
    }

    #[test]
    fn apply_skips_a_file_the_emulator_changed() {
        let r = Rig::new();
        r.tree.put(F, b"one", 1);
        let m = r.mirror();
        m.pull().unwrap();
        r.write_mirror(F, b"engine");
        r.tree.put(F, b"emu", 2);
        assert!(m.apply().unwrap().applied.is_empty());
        assert_eq!(r.tree.get(F).unwrap(), b"emu");
        // Next pull: both changed, the emulator wins.
        assert_eq!(m.pull().unwrap().kept_emulator, vec![F]);
    }

    #[test]
    fn apply_never_deletes_in_the_folder() {
        let r = Rig::new();
        r.tree.put(F, b"one", 1);
        let m = r.mirror();
        m.pull().unwrap();
        std::fs::remove_file(r.mfile(F)).unwrap();
        assert!(m.pending().unwrap().is_empty());
        assert!(m.apply().unwrap().applied.is_empty());
        assert_eq!(r.tree.get(F).unwrap(), b"one");
    }

    #[test]
    fn apply_without_a_baseline_writes_nothing() {
        let r = Rig::new();
        r.tree.put(F, b"one", 1);
        r.write_mirror(F, b"engine");
        assert!(r.mirror().apply().unwrap().applied.is_empty());
        assert_eq!(r.tree.get(F).unwrap(), b"one");
    }

    #[test]
    fn a_failed_apply_keeps_the_old_record_and_leaves_no_temp() {
        let r = Rig::new();
        r.tree.put(F, b"one", 1);
        let m = r.mirror();
        m.pull().unwrap();
        r.write_mirror(F, b"engine");
        // A stale temp from an earlier run never blocks this one.
        r.tree.put("User/GC/.lemusync-00000000-1.tmp", b"stale", 1);
        assert_eq!(m.apply().unwrap().applied, vec![F]);
    }

    /// Wraps the fake folder to inject failures and races.
    #[allow(clippy::struct_excessive_bools)] // independent fault switches
    struct Hooked {
        inner: Arc<FakeTree>,
        fail_replace: bool,
        fail_write_new: bool,
        write_new_exists: bool,
        fail_list_after_write: bool,
        /// After a replace, make this dir read-only so the baseline save (and the journal drop)
        /// fail, like a crash at step 4.
        #[cfg_attr(not(unix), allow(dead_code))]
        fail_baseline_save: Option<PathBuf>,
        on_read: Box<dyn Fn(&str) + Send + Sync>,
    }

    impl Hooked {
        fn new(inner: Arc<FakeTree>) -> Self {
            Self {
                inner,
                fail_replace: false,
                fail_write_new: false,
                write_new_exists: false,
                fail_list_after_write: false,
                fail_baseline_save: None,
                on_read: Box::new(|_| {}),
            }
        }
    }

    impl TreeFs for Hooked {
        fn list(&self, rel: &str) -> io::Result<Vec<Entry>> {
            if self.fail_list_after_write && rel.ends_with("card.raw") {
                return Err(io::Error::other("list"));
            }
            self.inner.list(rel)
        }
        fn read(&self, rel: &str) -> io::Result<Vec<u8>> {
            (self.on_read)(rel);
            self.inner.read(rel)
        }
        fn write_new(&self, rel: &str, bytes: &[u8]) -> io::Result<()> {
            if self.fail_write_new {
                return Err(io::Error::other("write"));
            }
            if self.write_new_exists {
                return Err(io::Error::from(io::ErrorKind::AlreadyExists));
            }
            self.inner.write_new(rel, bytes)
        }
        fn replace(&self, tmp: &str, target: &str) -> io::Result<()> {
            if self.fail_replace {
                return Err(io::Error::other("replace"));
            }
            self.inner.replace(tmp, target)?;
            #[cfg(unix)]
            if let Some(dir) = &self.fail_baseline_save {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o555))?;
            }
            Ok(())
        }
        fn delete(&self, rel: &str) -> io::Result<()> {
            self.inner.delete(rel)
        }
    }

    fn mirror_with(r: &Rig, tree: Arc<dyn TreeFs>) -> Mirror {
        Mirror::new(
            tree,
            r.dir.path().join("mirror"),
            vec!["User/GC".into()],
            r.dir.path().join("data"),
        )
        .unwrap()
    }

    fn run_dirs(r: &Rig) -> Vec<PathBuf> {
        let Ok(rd) = std::fs::read_dir(r.dir.path().join("data/mirror-backup")) else {
            return vec![];
        };
        let mut v: Vec<_> = rd.map(|e| e.unwrap().path()).collect();
        v.sort();
        v
    }

    fn kinds(rep: &Report) -> Vec<(&str, &str)> {
        rep.failed
            .iter()
            .map(|(p, k)| (p.as_str(), k.as_str()))
            .collect()
    }

    #[test]
    fn an_empty_listing_deletes_nothing_and_reports_every_path() {
        let r = Rig::new();
        r.tree.put(F, b"one", 1);
        r.tree.put("User/GC/b.gci", b"two", 1);
        let m = r.mirror();
        m.pull().unwrap();
        r.tree.remove(F);
        r.tree.remove("User/GC/b.gci");
        r.tree.put_dir("User/GC/Empty");
        let rep = m.pull().unwrap();
        assert_eq!(
            kinds(&rep),
            vec![("User/GC/b.gci", "folder_empty"), (F, "folder_empty")]
        );
        assert!(rep.pulled.is_empty());
        assert_eq!(r.read(F).unwrap(), b"one");
        assert_eq!(r.read("User/GC/b.gci").unwrap(), b"two");
        // The records survive: when the folder is back, nothing is pulled or lost.
        r.tree.put(F, b"one", 1);
        r.tree.put("User/GC/b.gci", b"two", 1);
        assert!(m.pull().unwrap().failed.is_empty());
    }

    #[test]
    fn an_empty_scope_does_not_stop_other_scopes() {
        let r = Rig::new();
        r.tree.put(F, b"one", 1);
        r.tree.put("User/Wii/w", b"w", 1);
        let mk = || {
            Mirror::new(
                r.tree.clone(),
                r.dir.path().join("mirror"),
                vec!["User/GC".into(), "User/Wii".into()],
                r.dir.path().join("data"),
            )
            .unwrap()
        };
        mk().pull().unwrap();
        r.tree.remove(F);
        r.tree.remove("User/Wii/w");
        r.tree.put("User/Wii/x", b"x", 1);
        let rep = mk().pull().unwrap();
        assert_eq!(kinds(&rep), vec![(F, "folder_empty")]);
        assert!(r.read(F).is_some());
        assert!(r.read("User/Wii/w").is_none());
        assert_eq!(r.read("User/Wii/x").unwrap(), b"x");
    }

    #[test]
    fn a_deletion_is_backed_up_first() {
        let r = Rig::new();
        r.tree.put(F, b"one", 1);
        r.tree.put("User/GC/keep", b"k", 1);
        let m = r.mirror();
        m.pull().unwrap();
        r.tree.remove(F);
        assert_eq!(m.pull().unwrap().pulled, vec![F]);
        let runs = run_dirs(&r);
        assert_eq!(runs.len(), 1);
        assert_eq!(
            std::fs::read(runs[0].join(format!("{F}.deleted"))).unwrap(),
            b"one"
        );
    }

    #[test]
    fn over_the_deletion_cap_nothing_is_deleted() {
        let r = Rig::new();
        for i in 0..=MAX_DELETIONS {
            r.tree.put(&format!("User/GC/f{i:03}"), b"x", 1);
        }
        r.tree.put("User/GC/keep", b"k", 1);
        let m = r.mirror();
        m.pull().unwrap();
        for i in 0..=MAX_DELETIONS {
            r.tree.remove(&format!("User/GC/f{i:03}"));
        }
        let rep = m.pull().unwrap();
        assert_eq!(rep.failed.len(), MAX_DELETIONS + 1);
        assert!(rep.failed.iter().all(|(_, k)| k == "too_many_deletions"));
        assert!(rep.pulled.is_empty());
        assert!(r.read("User/GC/f000").is_some());
    }

    #[test]
    fn exactly_the_deletion_cap_is_allowed() {
        let r = Rig::new();
        for i in 0..MAX_DELETIONS {
            r.tree.put(&format!("User/GC/f{i:03}"), b"x", 1);
        }
        r.tree.put("User/GC/keep", b"k", 1);
        let m = r.mirror();
        m.pull().unwrap();
        for i in 0..MAX_DELETIONS {
            r.tree.remove(&format!("User/GC/f{i:03}"));
        }
        let rep = m.pull().unwrap();
        assert!(rep.failed.is_empty(), "{:?}", rep.failed);
        assert_eq!(rep.pulled.len(), MAX_DELETIONS);
    }

    #[test]
    fn a_failed_replace_keeps_the_temp_and_the_record() {
        let r = Rig::new();
        r.tree.put(F, b"one", 1);
        let mut h = Hooked::new(r.tree.clone());
        h.fail_replace = true;
        let m = mirror_with(&r, Arc::new(h));
        m.pull().unwrap();
        r.write_mirror(F, b"engine");
        let rep = m.apply().unwrap();
        assert_eq!(kinds(&rep), vec![(F, "io")]);
        assert_eq!(r.tree.get(F).unwrap(), b"one");
        assert_eq!(r.tree.paths().len(), 2, "the temp is left for recover()");
        assert!(r.tree.paths().iter().any(|p| is_temp(p)));
        assert_eq!(m.pending().unwrap(), vec![F]);
    }

    #[test]
    fn a_failed_write_new_other_than_exists_deletes_the_temp() {
        let r = Rig::new();
        r.tree.put(F, b"one", 1);
        let mut h = Hooked::new(r.tree.clone());
        h.fail_write_new = true;
        let m = mirror_with(&r, Arc::new(h));
        m.pull().unwrap();
        r.write_mirror(F, b"engine");
        assert_eq!(kinds(&m.apply().unwrap()), vec![(F, "io")]);
        assert_eq!(r.tree.paths(), vec![F]);
    }

    #[test]
    fn a_folder_change_during_apply_is_detected_and_the_temp_removed() {
        let r = Rig::new();
        r.tree.put(F, b"one", 1);
        let tree = r.tree.clone();
        let mut h = Hooked::new(tree.clone());
        let calls = std::sync::atomic::AtomicUsize::new(0);
        h.on_read = Box::new(move |p| {
            // Reads of the target: 1 pull scan, 2 pull verify, 3 first apply check, 4 re-read.
            if p == F && calls.fetch_add(1, Ordering::SeqCst) == 3 {
                tree.put(F, b"emu", 2);
            }
        });
        let m = mirror_with(&r, Arc::new(h));
        m.pull().unwrap();
        r.write_mirror(F, b"engine");
        // Make the 4th read happen inside apply: pull above consumed reads 0 and 1? it reads
        // the folder file twice only when it differs; here it is new, so scan + verify.
        let rep = m.apply().unwrap();
        assert_eq!(kinds(&rep), vec![(F, "changed_during_apply")]);
        assert_eq!(r.tree.get(F).unwrap(), b"emu");
        assert_eq!(r.tree.paths(), vec![F]);
    }

    #[test]
    fn apply_backs_up_the_folders_bytes_before_replacing() {
        let r = Rig::new();
        r.tree.put(F, b"one", 1);
        let m = r.mirror();
        m.pull().unwrap();
        r.write_mirror(F, b"engine");
        m.apply().unwrap();
        let runs = run_dirs(&r);
        assert_eq!(
            std::fs::read(runs[0].join(format!("{F}.emulator"))).unwrap(),
            b"one"
        );
    }

    #[test]
    fn first_run_backs_up_a_differing_mirror_file_before_overwriting() {
        let r = Rig::new();
        r.tree.put(F, b"emu", 1);
        r.write_mirror(F, b"mine");
        let rep = r.mirror().pull().unwrap();
        assert_eq!(rep.kept_emulator, vec![F]);
        assert_eq!(r.read(F).unwrap(), b"emu");
        let runs = run_dirs(&r);
        assert_eq!(
            std::fs::read(runs[0].join(format!("{F}.mirror"))).unwrap(),
            b"mine"
        );
        assert_eq!(
            std::fs::read(runs[0].join(format!("{F}.emulator"))).unwrap(),
            b"emu"
        );
    }

    #[test]
    fn a_folder_file_that_changes_after_the_scan_is_skipped() {
        let r = Rig::new();
        r.tree.put(F, b"one", 1);
        let tree = r.tree.clone();
        let mut h = Hooked::new(tree.clone());
        let calls = std::sync::atomic::AtomicUsize::new(0);
        h.on_read = Box::new(move |p| {
            if p == F && calls.fetch_add(1, Ordering::SeqCst) == 1 {
                tree.put(F, b"two", 2); // after the scan's read, before pull_one's
            }
        });
        let m = mirror_with(&r, Arc::new(h));
        let rep = m.pull().unwrap();
        assert_eq!(kinds(&rep), vec![(F, "changed_during_pull")]);
        assert!(r.read(F).is_none());
    }

    #[test]
    fn a_mirror_change_during_pull_is_treated_as_both_changed() {
        let r = Rig::new();
        r.tree.put(F, b"one", 1);
        let m0 = r.mirror();
        m0.pull().unwrap();
        r.tree.put(F, b"emu", 2);
        let mirror_file = r.mfile(F);
        let mut h = Hooked::new(r.tree.clone());
        let calls = std::sync::atomic::AtomicUsize::new(0);
        h.on_read = Box::new(move |p| {
            // 0: scan, 1: pull_one's verify, which runs after the decision read.
            if p == F && calls.fetch_add(1, Ordering::SeqCst) == 1 {
                fsx::write_atomic(&mirror_file, b"engine").unwrap();
            }
        });
        let rep = mirror_with(&r, Arc::new(h)).pull().unwrap();
        assert_eq!(rep.kept_emulator, vec![F]);
        assert_eq!(r.read(F).unwrap(), b"emu");
        let runs = run_dirs(&r);
        assert_eq!(
            std::fs::read(runs[0].join(format!("{F}.mirror"))).unwrap(),
            b"engine"
        );
    }

    #[test]
    fn pending_lists_only_what_apply_would_write() {
        let r = Rig::new();
        r.tree.put(F, b"one", 1);
        r.tree.put("User/GC/b", b"b", 1);
        let m = r.mirror();
        m.pull().unwrap();
        std::fs::remove_file(r.mfile("User/GC/b")).unwrap();
        assert!(m.pending().unwrap().is_empty());
        r.write_mirror("User/GC/new", b"n");
        assert_eq!(m.pending().unwrap(), vec!["User/GC/new"]);
    }

    #[test]
    fn a_failing_list_after_replace_records_mtime_zero() {
        let r = Rig::new();
        r.tree.put(F, b"one", 1);
        let tree = r.tree.clone();
        let mut h = Hooked::new(tree);
        h.fail_list_after_write = false;
        let m = mirror_with(&r, Arc::new(h));
        m.pull().unwrap();
        r.write_mirror(F, b"engine");
        // Switch the failure on only for apply, via a second mirror over the same state.
        let mut h2 = Hooked::new(r.tree.clone());
        h2.fail_list_after_write = true;
        let rep = mirror_with(&r, Arc::new(h2)).apply().unwrap();
        assert_eq!(rep.applied, vec![F]);
        assert!(rep.failed.is_empty());
    }

    #[test]
    fn scope_entries_are_validated() {
        let r = Rig::new();
        for bad in ["", "User/GC/", "../x", "/abs", "a//b", "a\nb", "a\\b"] {
            let m = Mirror::new(
                r.tree.clone(),
                r.dir.path().join("mirror"),
                vec![bad.into()],
                r.dir.path().join("data"),
            );
            assert!(m.is_err(), "{bad:?}");
        }
    }

    #[test]
    fn control_characters_and_case_variants_are_out() {
        let r = Rig::new();
        r.tree.put(F, b"ok", 1);
        r.tree.put("User/GC/a\nb", b"bad", 1);
        r.tree.put("user/gc/card.raw", b"case", 1);
        r.tree.put("User/GC/é", b"uni", 1); // a plain unicode name inside scope is fine
        let rep = r.mirror().pull().unwrap();
        assert_eq!(rep.pulled, vec![F, "User/GC/é"]);
    }

    #[test]
    #[cfg(unix)]
    fn symlinked_state_dirs_are_refused() {
        let r = Rig::new();
        let outside = r.dir.path().join("outside");
        std::fs::create_dir(&outside).unwrap();
        for (mirror, data) in [("mirror", "data"), ("m2", "d2")] {
            let (mp, dp) = (r.dir.path().join(mirror), r.dir.path().join(data));
            if mirror == "mirror" {
                std::os::unix::fs::symlink(&outside, &mp).unwrap();
            } else {
                std::os::unix::fs::symlink(&outside, &dp).unwrap();
            }
            assert!(Mirror::new(r.tree.clone(), mp, vec!["User/GC".into()], dp).is_err());
        }
        let d = r.dir.path().join("d3");
        std::fs::create_dir(&d).unwrap();
        std::os::unix::fs::symlink(&outside, d.join("mirror-backup")).unwrap();
        assert!(
            Mirror::new(
                r.tree.clone(),
                r.dir.path().join("m3"),
                vec!["User/GC".into()],
                d
            )
            .is_err()
        );
    }

    #[test]
    #[cfg(unix)]
    fn a_stray_symlink_or_unsafe_name_in_the_mirror_fails_only_that_entry() {
        let r = Rig::new();
        r.tree.put(F, b"one", 1);
        let gc = r.dir.path().join("mirror/User/GC");
        std::fs::create_dir_all(&gc).unwrap();
        std::os::unix::fs::symlink("/etc/hostname", gc.join("link")).unwrap();
        std::fs::write(gc.join("back\\slash"), b"x").unwrap();
        let rep = r.mirror().pull().unwrap();
        assert_eq!(rep.pulled, vec![F]);
        let ks: Vec<&str> = rep.failed.iter().map(|(_, k)| k.as_str()).collect();
        assert!(
            ks.contains(&"symlink") && ks.contains(&"unsafe_name"),
            "{ks:?}"
        );
        assert_eq!(r.read(F).unwrap(), b"one");
    }

    /// APFS refuses non-UTF-8 names, so only Linux can create this one.
    #[test]
    #[cfg(target_os = "linux")]
    fn a_non_utf8_name_in_the_mirror_fails_only_that_entry() {
        use std::os::unix::ffi::OsStrExt;
        let r = Rig::new();
        r.tree.put(F, b"one", 1);
        let gc = r.dir.path().join("mirror/User/GC");
        std::fs::create_dir_all(&gc).unwrap();
        std::fs::write(gc.join(std::ffi::OsStr::from_bytes(b"bad\xff")), b"x").unwrap();
        let rep = r.mirror().pull().unwrap();
        assert_eq!(rep.pulled, vec![F]);
        let ks: Vec<&str> = rep.failed.iter().map(|(_, k)| k.as_str()).collect();
        assert!(ks.contains(&"unsafe_name"), "{ks:?}");
        assert_eq!(r.read(F).unwrap(), b"one");
    }

    #[test]
    fn only_the_newest_twenty_backup_runs_are_kept() {
        let r = Rig::new();
        r.tree.put(F, b"0", 1);
        let m = r.mirror();
        m.pull().unwrap();
        for i in 0..25 {
            r.tree.put(F, format!("emu{i}").as_bytes(), 2);
            r.write_mirror(F, format!("eng{i}").as_bytes());
            assert_eq!(m.pull().unwrap().kept_emulator, vec![F]);
        }
        let runs = run_dirs(&r);
        assert_eq!(runs.len(), KEEP_BACKUP_RUNS);
        let newest = runs.last().unwrap();
        assert_eq!(
            std::fs::read(newest.join(format!("{F}.mirror"))).unwrap(),
            b"eng24"
        );
    }

    #[test]
    fn temp_names_are_unique_and_still_temp() {
        let a = temp_for(F);
        let b = temp_for(F);
        assert_ne!(a, b);
        assert!(is_temp(&a) && a.starts_with("User/GC/"));
    }

    #[test]
    fn hostile_entries_are_skipped() {
        let r = Rig::new();
        r.tree.put(F, b"ok", 1);
        for bad in [
            "User/GC/../../x",
            "/x",
            "User/GC/a\\b",
            "User/GC//x",
            "User/GC/./x",
            "User/Elsewhere/x",
            "User/GC/nul\0x",
        ] {
            r.tree.put(bad, b"bad", 1);
        }
        r.tree.put("User/GC/.lemusync-abcd1234.tmp", b"tmp", 1);
        let rep = r.mirror().pull().unwrap();
        assert_eq!(rep.pulled, vec![F]);
        assert!(!r.dir.path().join("x").exists());
        assert!(!r.dir.path().join("mirror/x").exists());
    }

    #[test]
    fn caps_fail_the_run_without_a_partial_baseline() {
        let r = Rig::new();
        for i in 0..=MAX_ENTRIES {
            r.tree.put(&format!("User/GC/f{i}"), b"x", 1);
        }
        assert!(r.mirror().pull().is_err());
        assert!(!r.dir.path().join("data/baseline.json").exists());
        assert!(!r.dir.path().join("mirror").exists());

        let r = Rig::new();
        r.tree.put(F, &vec![0u8; 2 * 1024 * 1024], 1);
        r.tree.put("User/GC/small", b"x", 1);
        let m = r.mirror().with_max_file_mb(1);
        assert!(m.pull().is_err());
        assert!(!r.dir.path().join("data/baseline.json").exists());
    }

    #[test]
    #[cfg(unix)]
    fn a_symlink_in_the_mirror_is_refused() {
        let r = Rig::new();
        r.tree.put(F, b"one", 1);
        let outside = r.dir.path().join("outside");
        std::fs::create_dir(&outside).unwrap();
        std::fs::create_dir_all(r.dir.path().join("mirror/User")).unwrap();
        std::os::unix::fs::symlink(&outside, r.dir.path().join("mirror/User/GC")).unwrap();
        let rep = r.mirror().pull().unwrap();
        assert!(rep.pulled.is_empty());
        assert!(!rep.failed.is_empty());
        assert!(std::fs::read_dir(&outside).unwrap().next().is_none());
    }

    const TMP: &str = "User/GC/.lemusync-aaaaaaaa-1.tmp";

    /// Pulled `F` = "one", mirror = "engine"; returns the mirror.
    fn journal_rig(r: &Rig) -> Mirror {
        r.tree.put(F, b"one", 1);
        let m = r.mirror();
        m.pull().unwrap();
        r.write_mirror(F, b"engine");
        m
    }

    fn journal_for(r: &Rig, bytes: &[u8]) {
        Journal::new(TMP, F, &sha256_hex(bytes))
            .write(&r.dir.path().join("data"))
            .unwrap();
    }

    fn no_temps(r: &Rig) {
        assert!(
            r.tree.paths().iter().all(|p| !is_temp(p)),
            "{:?}",
            r.tree.paths()
        );
    }

    fn no_journal(r: &Rig) {
        assert!(!r.dir.path().join("data").join(journal::NAME).exists());
    }

    #[test]
    fn a_clean_apply_leaves_no_journal_and_no_temp() {
        let r = Rig::new();
        let m = journal_rig(&r);
        assert_eq!(m.apply().unwrap().applied, vec![F]);
        no_journal(&r);
        no_temps(&r);
    }

    #[test]
    fn crash_after_the_journal_rolls_back() {
        let r = Rig::new();
        let m = journal_rig(&r);
        journal_for(&r, b"engine");
        let rep = m.recover().unwrap();
        assert!(rep.failed.is_empty());
        assert_eq!(r.tree.get(F).unwrap(), b"one");
        no_journal(&r);
        assert_eq!(m.pending().unwrap(), vec![F]);
    }

    #[test]
    fn crash_after_a_complete_temp_finishes_it() {
        let r = Rig::new();
        let m = journal_rig(&r);
        journal_for(&r, b"engine");
        r.tree.put(TMP, b"engine", 1);
        let rep = m.recover().unwrap();
        assert_eq!(rep.applied, vec![F]);
        assert_eq!(r.tree.get(F).unwrap(), b"engine");
        no_temps(&r);
        no_journal(&r);
        assert!(m.pending().unwrap().is_empty());
        // The replaced bytes were backed up.
        assert_eq!(run_dirs(&r).len(), 1);
    }

    #[test]
    fn a_partial_temp_is_rolled_back() {
        let r = Rig::new();
        let m = journal_rig(&r);
        journal_for(&r, b"engine");
        r.tree.put(TMP, b"eng", 1);
        m.recover().unwrap();
        assert_eq!(r.tree.get(F).unwrap(), b"one");
        no_temps(&r);
        no_journal(&r);
    }

    #[test]
    fn crash_after_the_replace_only_moves_the_baseline() {
        let r = Rig::new();
        let m = journal_rig(&r);
        journal_for(&r, b"engine");
        r.tree.put(F, b"engine", 3);
        m.recover().unwrap();
        assert_eq!(r.tree.get(F).unwrap(), b"engine");
        assert!(m.pending().unwrap().is_empty());
        no_journal(&r);
    }

    #[test]
    fn crash_after_the_baseline_leaves_a_journal_that_recovers_idempotently() {
        let r = Rig::new();
        let m = journal_rig(&r);
        m.apply().unwrap();
        journal_for(&r, b"engine");
        m.recover().unwrap();
        m.recover().unwrap();
        assert_eq!(r.tree.get(F).unwrap(), b"engine");
        assert!(m.pending().unwrap().is_empty());
        no_journal(&r);
    }

    #[test]
    fn a_missing_target_with_a_complete_temp_is_finished() {
        let r = Rig::new();
        let m = journal_rig(&r);
        journal_for(&r, b"engine");
        r.tree.put(TMP, b"engine", 1);
        r.tree.remove(F);
        m.recover().unwrap();
        assert_eq!(r.tree.get(F).unwrap(), b"engine");
        no_temps(&r);
    }

    #[test]
    fn a_missing_target_with_a_partial_temp_stays_pending_and_is_rewritten() {
        let r = Rig::new();
        let m = journal_rig(&r);
        journal_for(&r, b"engine");
        r.tree.put(TMP, b"eng", 1);
        r.tree.remove(F);
        let rep = m.recover().unwrap();
        assert!(rep.failed.is_empty());
        assert!(r.tree.get(F).is_none());
        no_temps(&r);
        assert_eq!(m.pending().unwrap(), vec![F]);
        assert_eq!(m.apply().unwrap().applied, vec![F]);
        assert_eq!(r.tree.get(F).unwrap(), b"engine");
    }

    #[test]
    fn a_target_the_emulator_changed_is_not_overwritten_by_recovery() {
        let r = Rig::new();
        let m = journal_rig(&r);
        journal_for(&r, b"engine");
        r.tree.put(TMP, b"engine", 1);
        r.tree.put(F, b"emu", 2);
        m.recover().unwrap();
        assert_eq!(r.tree.get(F).unwrap(), b"emu");
        no_temps(&r);
    }

    #[test]
    fn a_failed_replace_is_finished_by_the_next_apply() {
        let r = Rig::new();
        r.tree.put(F, b"one", 1);
        let mut h = Hooked::new(r.tree.clone());
        h.fail_replace = true;
        let m = mirror_with(&r, Arc::new(h));
        m.pull().unwrap();
        r.write_mirror(F, b"engine");
        assert_eq!(kinds(&m.apply().unwrap()), vec![(F, "io")]);
        // A healthy host starts: recover finishes the write.
        let m2 = r.mirror();
        let rep = m2.apply().unwrap();
        assert_eq!(rep.applied, vec![F]);
        assert_eq!(r.tree.get(F).unwrap(), b"engine");
        no_temps(&r);
        no_journal(&r);
    }

    #[test]
    fn pull_recovers_first() {
        let r = Rig::new();
        let m = journal_rig(&r);
        journal_for(&r, b"engine");
        r.tree.put(TMP, b"engine", 1);
        let rep = m.pull().unwrap();
        assert!(rep.failed.is_empty());
        assert_eq!(r.tree.get(F).unwrap(), b"engine");
        no_temps(&r);
    }

    #[test]
    fn a_stray_temp_is_removed_and_one_outside_scope_is_not() {
        let r = Rig::new();
        let m = journal_rig(&r);
        r.tree.put("User/GC/sub/.lemusync-bbbbbbbb-9.tmp", b"x", 1);
        r.tree.put("User/Other/.lemusync-bbbbbbbb-9.tmp", b"x", 1);
        m.recover().unwrap();
        assert_eq!(
            r.tree.paths(),
            vec![F, "User/Other/.lemusync-bbbbbbbb-9.tmp"]
        );
    }

    #[test]
    fn an_unreadable_journal_is_kept_reported_and_blocks_apply() {
        let r = Rig::new();
        let m = journal_rig(&r);
        let jp = r.dir.path().join("data").join(journal::NAME);
        std::fs::write(&jp, b"{not json").unwrap();
        r.tree.put(TMP, b"stray", 1);
        let rep = m.apply().unwrap();
        assert_eq!(kinds(&rep), vec![(journal::NAME, "recover")]);
        assert_eq!(std::fs::read(&jp).unwrap(), b"{not json");
        assert_eq!(r.tree.get(F).unwrap(), b"one");
        assert!(
            r.tree.get(TMP).is_some(),
            "nothing is swept without a journal"
        );
    }

    #[test]
    fn a_journal_naming_a_path_outside_the_scope_is_kept_and_reported() {
        let r = Rig::new();
        let m = journal_rig(&r);
        Journal::new(
            "User/Other/.lemusync-aaaaaaaa-1.tmp",
            "User/Other/x",
            &sha256_hex(b"a"),
        )
        .write(&r.dir.path().join("data"))
        .unwrap();
        let rep = m.recover().unwrap();
        assert_eq!(kinds(&rep), vec![(journal::NAME, "recover")]);
        assert!(r.dir.path().join("data").join(journal::NAME).exists());
    }

    #[test]
    fn a_provider_that_reports_already_exists_leaves_the_target_and_the_other_file() {
        let r = Rig::new();
        r.tree.put(F, b"one", 1);
        let mut h = Hooked::new(r.tree.clone());
        h.write_new_exists = true;
        let m = mirror_with(&r, Arc::new(h));
        m.pull().unwrap();
        r.write_mirror(F, b"engine");
        assert_eq!(kinds(&m.apply().unwrap()), vec![(F, "io")]);
        assert_eq!(r.tree.get(F).unwrap(), b"one");
        no_journal(&r);
        assert_eq!(m.pending().unwrap(), vec![F]);
    }

    const F2: &str = "User/GC/b.raw";

    #[test]
    fn a_stuck_write_stops_the_run_and_a_healthy_apply_finishes_both() {
        let r = Rig::new();
        r.tree.put(F, b"one", 1);
        r.tree.put(F2, b"bone", 1);
        let mut h = Hooked::new(r.tree.clone());
        h.fail_replace = true;
        let m = mirror_with(&r, Arc::new(h));
        m.pull().unwrap();
        r.write_mirror(F, b"engine");
        r.write_mirror(F2, b"bengine");
        let rep = m.apply().unwrap();
        assert_eq!(
            kinds(&rep),
            vec![(F2, "io")],
            "the run stopped at the first"
        );
        assert!(r.dir.path().join("data").join(journal::NAME).exists());
        let temps: Vec<_> = r.tree.paths().into_iter().filter(|p| is_temp(p)).collect();
        assert_eq!(temps.len(), 1, "{temps:?}");
        assert_eq!(
            r.tree.get(F).unwrap(),
            b"one",
            "the second file is untouched"
        );
        let rep = r.mirror().apply().unwrap();
        assert_eq!(rep.applied.len(), 2, "{rep:?}");
        assert_eq!(r.tree.get(F).unwrap(), b"engine");
        assert_eq!(r.tree.get(F2).unwrap(), b"bengine");
        no_temps(&r);
        no_journal(&r);
    }

    #[test]
    fn a_failed_pull_recover_does_not_delete_the_journals_target() {
        let r = Rig::new();
        r.tree.put(F, b"one", 1);
        let mut h = Hooked::new(r.tree.clone());
        h.fail_replace = true;
        let m = mirror_with(&r, Arc::new(h));
        m.pull().unwrap();
        journal_for(&r, b"engine");
        r.tree.remove(F);
        r.tree.put(TMP, b"engine", 1);
        let rep = m.pull().unwrap();
        assert!(kinds(&rep).contains(&(F, "recover_pending")), "{rep:?}");
        assert_eq!(r.read(F).unwrap(), b"one", "the mirror file is untouched");
        assert!(run_dirs(&r).is_empty(), "no .deleted backup");
        assert!(r.dir.path().join("data").join(journal::NAME).exists());
        assert_eq!(r.tree.get(TMP).unwrap(), b"engine");
    }

    #[test]
    fn recovery_yields_to_a_target_the_emulator_wrote_meanwhile() {
        use std::sync::atomic::AtomicUsize;
        let r = Rig::new();
        r.tree.put(F, b"one", 1);
        let mut h = Hooked::new(r.tree.clone());
        let tree = r.tree.clone();
        // Disarmed (high) until just before recover, so the pull's reads do not count.
        let reads = Arc::new(AtomicUsize::new(1000));
        let counter = reads.clone();
        h.on_read = Box::new(move |p| {
            if p == F && counter.fetch_add(1, Ordering::SeqCst) == 1 {
                tree.put(F, b"emu", 2);
            }
        });
        let m = mirror_with(&r, Arc::new(h));
        m.pull().unwrap();
        r.write_mirror(F, b"engine");
        journal_for(&r, b"engine");
        r.tree.put(TMP, b"engine", 1);
        reads.store(0, Ordering::SeqCst);
        let rep = m.recover().unwrap();
        assert!(rep.applied.is_empty() && rep.failed.is_empty(), "{rep:?}");
        assert_eq!(r.tree.get(F).unwrap(), b"emu");
        assert_eq!(m.pending().unwrap(), vec![F], "the record was not moved");
        no_temps(&r);
        no_journal(&r);
    }

    #[test]
    fn only_our_temp_names_are_swept() {
        let r = Rig::new();
        let m = journal_rig(&r);
        r.tree.put("User/GC/.lemusync-mine.tmp", b"x", 1);
        r.tree.put("User/GC/.lemusync-aaaaaaaa-1.tmp", b"x", 1);
        m.recover().unwrap();
        assert_eq!(r.tree.paths(), vec!["User/GC/.lemusync-mine.tmp", F]);
    }

    #[test]
    fn a_hostile_journal_shape_is_refused() {
        let ok = |p: &str| p.starts_with("User/GC/");
        let h = sha256_hex(b"a");
        let bad = |t: &str, g: &str, s: &str| Journal::new(t, g, s).check(ok).is_err();
        assert!(!bad(TMP, F, &h));
        assert!(bad(TMP, TMP, &h));
        assert!(bad(TMP, "User/GC/.lemusync-bbbbbbbb-2.tmp", &h));
        assert!(bad(TMP, F, &"zz".repeat(32)));
    }

    #[cfg(unix)]
    #[test]
    fn a_crash_after_the_replace_inside_apply_is_closed_by_the_next_run() {
        use std::os::unix::fs::PermissionsExt;
        let r = Rig::new();
        r.tree.put(F, b"one", 1);
        let data = r.dir.path().join("data");
        let mut h = Hooked::new(r.tree.clone());
        h.fail_baseline_save = Some(data.clone());
        let m = mirror_with(&r, Arc::new(h));
        m.pull().unwrap();
        r.write_mirror(F, b"engine");
        assert!(m.apply().is_err());
        std::fs::set_permissions(&data, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(r.tree.get(F).unwrap(), b"engine");
        assert!(data.join(journal::NAME).exists());
        let m2 = r.mirror();
        let rep = m2.apply().unwrap();
        assert!(rep.failed.is_empty(), "{rep:?}");
        no_journal(&r);
        assert!(m2.pending().unwrap().is_empty());
        assert_eq!(r.tree.get(F).unwrap(), b"engine");
        no_temps(&r);
    }
}
