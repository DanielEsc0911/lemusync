//! The local activity log: append-only JSONL at `<data>/activity.jsonl`, written by the daemon
//! from its Event stream, never from the engine save path (D67, B3). Rotates at 5 MiB and keeps
//! 3 old files (same scheme as the text log). Text is redacted; no paths, no secrets (B2).
//! Spec: docs/specs/ui/activity.md.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};

use crate::logging::{KEEP, MAX_BYTES, RotatingFile};

/// File name under the data dir.
pub const FILE_NAME: &str = "activity.jsonl";
/// Entry shape version.
pub const FORMAT: u32 = 1;

/// What happened.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivityKind {
    Sync,
    Conflict,
    Restore,
    Resolve,
    Error,
}

/// One log line.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityEntry {
    pub format: u32,
    pub ts_ms: u64,
    pub kind: ActivityKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emulator: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub player: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
}

impl ActivityEntry {
    /// A bare entry of `kind` at `ts_ms`.
    #[must_use]
    pub fn new(kind: ActivityKind, ts_ms: u64) -> Self {
        Self {
            format: FORMAT,
            ts_ms,
            kind,
            game: None,
            emulator: None,
            player: None,
            device: None,
            detail: None,
            code: None,
        }
    }
}

/// The reader's answer. (Task 5 may move this into `lemusync-api` as the wire shape.)
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityReport {
    pub api_version: u32,
    /// Newest first.
    pub entries: Vec<ActivityEntry>,
}

/// The log. Cheap to share by reference; appends serialize on a mutex.
pub struct ActivityLog {
    path: PathBuf,
    max: u64,
    keep: usize,
    file: Mutex<Option<RotatingFile>>,
}

impl ActivityLog {
    /// A log under `data_dir`. Nothing is created until the first append.
    #[must_use]
    pub fn new(data_dir: &Path) -> Self {
        Self::with_limits(data_dir.join(FILE_NAME), MAX_BYTES, KEEP)
    }

    fn with_limits(path: PathBuf, max: u64, keep: usize) -> Self {
        Self {
            path,
            max,
            keep,
            file: Mutex::new(None),
        }
    }

    /// Appends one entry. Best effort: any failure is logged at debug and dropped (B3).
    pub fn append(&self, mut entry: ActivityEntry) {
        entry.format = FORMAT;
        for f in [
            &mut entry.game,
            &mut entry.emulator,
            &mut entry.player,
            &mut entry.device,
            &mut entry.detail,
            &mut entry.code,
        ]
        .into_iter()
        .flatten()
        {
            *f = lemusync_engine::redact(f);
        }
        let Ok(mut line) = serde_json::to_vec(&entry) else {
            return;
        };
        line.push(b'\n');
        let mut slot = self.file.lock().unwrap_or_else(PoisonError::into_inner);
        let result = (|| {
            if slot.is_none() {
                *slot = Some(RotatingFile::open(&self.path, self.max, self.keep)?);
            }
            match slot.as_mut() {
                Some(f) => f.write_record(&line),
                None => Ok(()),
            }
        })();
        if let Err(e) = result {
            *slot = None;
            tracing::debug!("activity entry dropped: {e}");
        }
    }

    /// Entries newest first, at most `limit`, with `ts_ms >= since_ms` and of `kind` when given.
    /// Reads the rotated files too; lines that do not parse, or a newer `format`, are skipped.
    #[must_use]
    pub fn read(
        &self,
        limit: usize,
        since_ms: Option<u64>,
        kind: Option<ActivityKind>,
    ) -> ActivityReport {
        let mut files: Vec<PathBuf> = (1..=self.keep)
            .map(|n| {
                let mut name = self.path.as_os_str().to_owned();
                name.push(format!(".{n}"));
                PathBuf::from(name)
            })
            .collect();
        files.insert(0, self.path.clone());
        // `files` is newest file first; within a file, lines are oldest first.
        let mut entries = Vec::new();
        'files: for f in &files {
            let Ok(text) = std::fs::read_to_string(f) else {
                continue;
            };
            for line in text.lines().rev() {
                let Ok(e) = serde_json::from_str::<ActivityEntry>(line) else {
                    continue;
                };
                if e.format > FORMAT
                    || since_ms.is_some_and(|s| e.ts_ms < s)
                    || kind.is_some_and(|k| e.kind != k)
                {
                    continue;
                }
                entries.push(e);
                if entries.len() >= limit {
                    break 'files;
                }
            }
        }
        ActivityReport {
            api_version: lemusync_api::API_VERSION,
            entries,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn log(dir: &Path) -> ActivityLog {
        ActivityLog::new(dir)
    }

    fn e(kind: ActivityKind, ts: u64) -> ActivityEntry {
        ActivityEntry::new(kind, ts)
    }

    #[test]
    fn newest_first_with_limit() {
        let d = tempfile::tempdir().unwrap();
        let l = log(d.path());
        for i in 1..=5 {
            l.append(e(ActivityKind::Sync, i));
        }
        let r = l.read(3, None, None);
        assert_eq!(r.api_version, lemusync_api::API_VERSION);
        let ts: Vec<_> = r.entries.iter().map(|x| x.ts_ms).collect();
        assert_eq!(ts, [5, 4, 3]);
    }

    #[test]
    fn filters_by_kind_and_since() {
        let d = tempfile::tempdir().unwrap();
        let l = log(d.path());
        l.append(e(ActivityKind::Sync, 1));
        l.append(e(ActivityKind::Conflict, 2));
        l.append(e(ActivityKind::Error, 3));
        l.append(e(ActivityKind::Conflict, 4));
        let c = l.read(10, None, Some(ActivityKind::Conflict));
        assert_eq!(c.entries.len(), 2);
        assert!(c.entries.iter().all(|x| x.kind == ActivityKind::Conflict));
        let s = l.read(10, Some(3), None);
        assert_eq!(
            s.entries.iter().map(|x| x.ts_ms).collect::<Vec<_>>(),
            [4, 3]
        );
    }

    #[test]
    fn rotation_keeps_three_old_files_and_reads_across() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join(FILE_NAME);
        let l = ActivityLog::with_limits(path.clone(), 200, 3);
        for i in 1..=40 {
            l.append(e(ActivityKind::Sync, i));
        }
        assert!(path.exists());
        for n in 1..=3 {
            assert!(d.path().join(format!("{FILE_NAME}.{n}")).exists());
        }
        assert!(!d.path().join(format!("{FILE_NAME}.4")).exists());
        let r = l.read(100, None, None);
        assert_eq!(r.entries[0].ts_ms, 40);
        assert!(r.entries.len() > 5 && r.entries.len() < 40);
        let ts: Vec<_> = r.entries.iter().map(|x| x.ts_ms).collect();
        assert!(ts.windows(2).all(|w| w[0] > w[1]), "{ts:?}");
    }

    #[cfg(unix)]
    #[test]
    fn unwritable_dir_drops_the_entry() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let ro = d.path().join("ro");
        std::fs::create_dir(&ro).unwrap();
        std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o500)).unwrap();
        let l = log(&ro);
        l.append(e(ActivityKind::Error, 1));
        assert_eq!(l.read(10, None, None).entries.len(), 0);
        std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o700)).unwrap();
    }

    #[test]
    fn malformed_unknown_and_newer_lines_are_skipped() {
        let d = tempfile::tempdir().unwrap();
        let l = log(d.path());
        l.append(e(ActivityKind::Sync, 1));
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(d.path().join(FILE_NAME))
            .unwrap();
        writeln!(f, "not json").unwrap();
        writeln!(f, r#"{{"format":1,"ts_ms":5,"kind":"weird"}}"#).unwrap();
        writeln!(f, r#"{{"format":2,"ts_ms":6,"kind":"sync"}}"#).unwrap();
        drop(f);
        l.append(e(ActivityKind::Sync, 7));
        let ts: Vec<_> = l
            .read(10, None, None)
            .entries
            .iter()
            .map(|x| x.ts_ms)
            .collect();
        assert_eq!(ts, [7, 1]);
    }

    #[test]
    fn text_is_redacted() {
        let d = tempfile::tempdir().unwrap();
        let l = log(d.path());
        let mut x = e(ActivityKind::Error, 1);
        x.detail = Some("failed refresh_token=abc123secret".into());
        l.append(x);
        let r = l.read(1, None, None);
        assert!(
            !r.entries[0]
                .detail
                .as_deref()
                .unwrap()
                .contains("abc123secret")
        );
    }
}
