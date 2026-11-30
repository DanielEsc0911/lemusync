//! A private mirror of an emulator folder reached through SAF (D63). Pull copies the folder into
//! the mirror and never writes the folder. Apply writes the mirror back only where the folder
//! still holds the bytes we last saw. Android spec §Folder access.

mod baseline;
mod fake;
mod tree;

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use lemusync_engine::fsx;

use baseline::{Baseline, Record, sha256_hex};
pub use fake::FakeTree;
pub use tree::{Entry, TreeFs};
use tree::{MAX_ENTRIES, MAX_FILE_BYTES, in_scope, is_safe, is_temp};

/// What a run did, by relative path.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Folder bytes copied into the mirror.
    pub pulled: Vec<String>,
    /// Mirror files that differ from the baseline (set by `apply`; `pending()` is the live view).
    pub pending: Vec<String>,
    /// Mirror bytes written into the folder.
    pub applied: Vec<String>,
    /// Paths where the emulator's bytes won over a changed mirror file (both are backed up).
    pub kept_emulator: Vec<String>,
}

pub struct Mirror {
    tree: Arc<dyn TreeFs>,
    dir: PathBuf,
    scope: Vec<String>,
    state_dir: PathBuf,
    max_file_bytes: u64,
}

struct Seen {
    entry: Entry,
    bytes: Vec<u8>,
    sha: String,
}

impl Seen {
    fn record(&self) -> Record {
        Record {
            size: self.bytes.len() as u64,
            mtime_ms: self.entry.mtime_ms,
            sha256: self.sha.clone(),
        }
    }
}

impl Mirror {
    /// `scope`: the folder-relative subtrees to mirror. `state_dir` holds `baseline.json` and
    /// `mirror-backup/` (the app's `<filesDir>/data`).
    #[must_use]
    pub fn new(
        tree: Arc<dyn TreeFs>,
        mirror_dir: PathBuf,
        scope: Vec<String>,
        state_dir: PathBuf,
    ) -> Self {
        Self {
            tree,
            dir: mirror_dir,
            scope,
            state_dir,
            max_file_bytes: MAX_FILE_BYTES,
        }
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

    /// Every mirror file in scope.
    fn mirror_files(&self) -> io::Result<BTreeSet<String>> {
        let mut out = BTreeSet::new();
        for s in &self.scope {
            let dir = self.mirror_path(s)?;
            if !dir.is_dir() {
                continue;
            }
            for (rel, _) in fsx::list_files(&dir)? {
                out.insert(format!("{s}/{rel}"));
            }
        }
        Ok(out)
    }

    /// The folder's files in scope, validated, read and hashed. Fails on a cap, before anything
    /// is written. Always hashes (V-AND-10: mtimes are not trusted yet).
    fn scan_folder(&self) -> io::Result<BTreeMap<String, Seen>> {
        let mut out = BTreeMap::new();
        for s in &self.scope {
            let entries = self.tree.list(s)?;
            if entries.len() > MAX_ENTRIES {
                return Err(io::Error::other(format!(
                    "{s}: more than {MAX_ENTRIES} files"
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
                if entry.size > self.max_file_bytes {
                    return Err(io::Error::other(format!(
                        "{}: file over the size cap",
                        entry.path
                    )));
                }
                let bytes = self.tree.read(&entry.path)?;
                if bytes.len() as u64 > self.max_file_bytes {
                    return Err(io::Error::other(format!(
                        "{}: file over the size cap",
                        entry.path
                    )));
                }
                let sha = sha256_hex(&bytes);
                out.insert(entry.path.clone(), Seen { entry, bytes, sha });
            }
        }
        Ok(out)
    }

    fn backup_both(&self, rel: &str, emulator: &[u8], mirror: &[u8]) -> io::Result<()> {
        let ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        let base = self.state_dir.join("mirror-backup").join(ms.to_string());
        fsx::write_atomic(&base.join(format!("{rel}.emulator")), emulator)?;
        fsx::write_atomic(&base.join(format!("{rel}.mirror")), mirror)
    }

    /// Folder to mirror. Never writes the folder.
    ///
    /// # Errors
    /// A cap, an unreadable folder, or an unreadable baseline fails the run with nothing
    /// recorded. A failing path is logged and keeps its old baseline record.
    pub fn pull(&self) -> io::Result<Report> {
        // Task 6: recover() goes here.
        let folder = self.scan_folder()?;
        let loaded = Baseline::load(&self.baseline_path())?;
        let mut report = Report::default();
        let Some(mut base) = loaded else {
            // First run, or a lost baseline: the folder wins, nothing is pushed.
            let mut next = Baseline::empty();
            for (path, seen) in &folder {
                self.mirror_write(&path.clone(), &seen.bytes)?;
                next.files.insert(path.clone(), seen.record());
                report.pulled.push(path.clone());
            }
            for path in self.mirror_files()? {
                if !folder.contains_key(&path) {
                    tracing::info!("mirror: {path} is only in the mirror, left alone");
                }
            }
            next.save(&self.baseline_path())?;
            return Ok(report);
        };

        let mut paths: BTreeSet<String> = base.files.keys().cloned().collect();
        paths.extend(folder.keys().cloned());
        paths.extend(self.mirror_files()?);
        for path in paths {
            if !in_scope(&path, &self.scope) || is_temp(&path) {
                continue;
            }
            if let Err(e) = self.pull_one(&path, folder.get(&path), &mut base, &mut report) {
                tracing::warn!("mirror: {path}: {e}");
            }
        }
        base.save(&self.baseline_path())?;
        Ok(report)
    }

    fn pull_one(
        &self,
        path: &str,
        folder: Option<&Seen>,
        base: &mut Baseline,
        report: &mut Report,
    ) -> io::Result<()> {
        let recorded = base.files.get(path).cloned();
        let mirror = self.mirror_read(path)?;
        let mirror_sha = mirror.as_deref().map(sha256_hex);
        if let Some(seen) = folder {
            if recorded.as_ref().is_some_and(|r| r.sha256 == seen.sha) {
                return Ok(()); // folder unchanged; a changed mirror is pending
            }
            let mirror_is_baseline = match (&mirror_sha, &recorded) {
                (None, _) => true,
                (Some(m), Some(r)) => *m == r.sha256,
                (Some(_), None) => false,
            };
            if mirror_sha.as_deref() == Some(seen.sha.as_str()) {
                // Both sides already agree.
            } else if mirror_is_baseline {
                self.mirror_write(path, &seen.bytes)?;
                report.pulled.push(path.to_owned());
            } else if let Some(m) = &mirror {
                // Both changed to different bytes: the emulator's bytes win (D63).
                self.backup_both(path, &seen.bytes, m)?;
                self.mirror_write(path, &seen.bytes)?;
                report.pulled.push(path.to_owned());
                report.kept_emulator.push(path.to_owned());
            }
            base.files.insert(path.to_owned(), seen.record());
        } else {
            let Some(r) = recorded else { return Ok(()) }; // mirror-only: pending
            if mirror_sha.as_deref() == Some(r.sha256.as_str()) {
                std::fs::remove_file(self.mirror_path(path)?)?;
                report.pulled.push(path.to_owned());
            }
            // Mirror changed (or already gone): keep it; without a record it is pending.
            base.files.remove(path);
        }
        Ok(())
    }

    /// Mirror files that differ from the baseline, plus baselined files the mirror lost.
    ///
    /// # Errors
    /// An unreadable mirror or baseline.
    pub fn pending(&self) -> io::Result<Vec<String>> {
        let base = Baseline::load(&self.baseline_path())?.unwrap_or_else(Baseline::empty);
        let mirror = self.mirror_files()?;
        let mut out = Vec::new();
        for path in &mirror {
            let differs = match (self.mirror_read(path)?, base.files.get(path)) {
                (Some(b), Some(r)) => sha256_hex(&b) != r.sha256,
                (Some(_), None) => true,
                (None, _) => false,
            };
            if differs {
                out.push(path.clone());
            }
        }
        for path in base.files.keys() {
            if !mirror.contains(path) && in_scope(path, &self.scope) {
                out.push(path.clone()); // deleted in the mirror; apply never deletes
            }
        }
        out.sort();
        Ok(out)
    }

    /// Mirror to folder, per pending path, only where the folder still has the baseline's bytes
    /// (or no file and no record). Never deletes in the folder. Needs a prior `pull`.
    ///
    /// # Errors
    /// An unreadable mirror or baseline. A failing path is logged and keeps its old record.
    pub fn apply(&self) -> io::Result<Report> {
        // Task 6: recover() goes here.
        let mut report = Report::default();
        let Some(mut base) = Baseline::load(&self.baseline_path())? else {
            tracing::info!("mirror: nothing applied, no baseline yet (pull first)");
            return Ok(report);
        };
        report.pending = self.pending()?;
        for path in report.pending.clone() {
            match self.apply_one(&path, &mut base) {
                Ok(true) => report.applied.push(path),
                Ok(false) => {}
                Err(e) => tracing::warn!("mirror: {path}: {e}"),
            }
        }
        base.save(&self.baseline_path())?;
        Ok(report)
    }

    fn apply_one(&self, path: &str, base: &mut Baseline) -> io::Result<bool> {
        let Some(bytes) = self.mirror_read(path)? else {
            tracing::info!("mirror: {path} was deleted in the mirror, not deleted in the folder");
            return Ok(false);
        };
        let current = match self.tree.read(path) {
            Ok(b) => Some(b),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        let unchanged = match (&current, base.files.get(path)) {
            (Some(c), Some(r)) => sha256_hex(c) == r.sha256,
            (None, None) => true,
            _ => false,
        };
        if !unchanged {
            tracing::info!("mirror: {path} changed in the folder, skipped (pulled next time)");
            return Ok(false);
        }
        let sha = sha256_hex(&bytes);
        let tmp = temp_for(path, &sha);
        // Task 6: journal {tmp, target, sha256} is written here, before write_new.
        let result = self
            .tree
            .write_new(&tmp, &bytes)
            .and_then(|()| self.tree.replace(&tmp, path));
        if let Err(e) = result {
            if e.kind() != io::ErrorKind::AlreadyExists {
                let _ = self.tree.delete(&tmp);
            }
            return Err(e);
        }
        let mtime_ms = self
            .tree
            .list(path)?
            .into_iter()
            .find(|e| e.path == path)
            .map_or(0, |e| e.mtime_ms);
        base.files.insert(
            path.to_owned(),
            Record {
                size: bytes.len() as u64,
                mtime_ms,
                sha256: sha,
            },
        );
        Ok(true)
    }
}

/// `.lemusync-<sha8>.tmp` next to the target.
fn temp_for(path: &str, sha: &str) -> String {
    let name = format!(".lemusync-{}.tmp", &sha[..8]);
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
        assert_eq!(m.pending().unwrap(), vec![F]);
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
        // The provider renames on create: the temp name already exists.
        let sha = sha256_hex(b"engine");
        r.tree.put(&temp_for(F, &sha), b"squatter", 1);
        assert!(m.apply().unwrap().applied.is_empty());
        assert_eq!(r.tree.get(F).unwrap(), b"one");
        assert_eq!(m.pending().unwrap(), vec![F]);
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
        assert!(r.mirror().pull().is_err());
        assert!(std::fs::read_dir(&outside).unwrap().next().is_none());
    }
}
