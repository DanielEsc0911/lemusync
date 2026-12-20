//! The local activity log: append-only JSONL at `<data>/activity.jsonl`, written by the daemon
//! from its Event stream, never from the engine save path (D67, B3). Rotates at 5 MiB and keeps
//! 3 old files (same scheme as the text log). Text is redacted; no paths, no secrets (B2).
//! Spec: docs/specs/ui/activity.md.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};

use lemusync_api::{ActivityEntry, ActivityKind, ActivityReport, ErrorBody, Request, Response};

use crate::logging::{KEEP, MAX_BYTES, RotatingFile};

/// File name under the data dir.
pub const FILE_NAME: &str = "activity.jsonl";
/// Entry shape version.
pub const FORMAT: u32 = 1;

/// A bare entry of `kind` at `ts_ms`.
#[must_use]
pub fn new_entry(kind: ActivityKind, ts_ms: u64) -> ActivityEntry {
    ActivityEntry {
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

/// The most entries one request returns, so a response stays small (B3).
pub const MAX_LIMIT: u32 = 1000;

/// Entries the writer queue holds before new ones are dropped.
const QUEUE: usize = 256;
/// Longest text field, in chars.
const FIELD_CAP: usize = 256;

enum Msg {
    Entry(Vec<u8>),
    Flush(mpsc::SyncSender<()>),
}

/// The log. Appends are handed to a dedicated writer thread through a bounded queue, so the
/// caller (the daemon's event loop) never does file I/O (B3). Dropping the log closes the queue
/// and detaches the thread: it writes what is queued and ends. It is never joined, so a write
/// stuck on a stalled disk cannot hold up daemon shutdown; entries still queued at exit may be
/// lost (best effort, D67).
pub struct ActivityLog {
    path: PathBuf,
    keep: usize,
    tx: Option<mpsc::SyncSender<Msg>>,
}

impl ActivityLog {
    /// A log under `data_dir`. Nothing is created until the first append.
    #[must_use]
    pub fn new(data_dir: &Path) -> Self {
        Self::with_limits(data_dir.join(FILE_NAME), MAX_BYTES, KEEP)
    }

    fn with_limits(path: PathBuf, max: u64, keep: usize) -> Self {
        let (tx, rx) = mpsc::sync_channel::<Msg>(QUEUE);
        let p = path.clone();
        let spawned = std::thread::Builder::new()
            .name("activity-log".into())
            .spawn(move || write_loop(&rx, &p, max, keep))
            .is_ok();
        Self {
            path,
            keep,
            tx: spawned.then_some(tx),
        }
    }

    /// Queues one entry. Never blocks and never does I/O: a full queue (or a dead writer) drops
    /// the entry with a debug log; the writer drops it too if the disk refuses it (B3).
    pub fn append(&self, mut entry: ActivityEntry) {
        entry.format = FORMAT;
        for f in [
            &mut entry.game,
            &mut entry.emulator,
            &mut entry.player,
            &mut entry.device,
            &mut entry.code,
        ]
        .into_iter()
        .flatten()
        {
            *f = cap(&lemusync_engine::redact(f));
        }
        if let Some(d) = &mut entry.detail {
            *d = cap(&scrub_paths(&lemusync_engine::redact(d)));
        }
        let Ok(mut line) = serde_json::to_vec(&entry) else {
            return;
        };
        line.push(b'\n');
        let Some(tx) = &self.tx else { return };
        if tx.try_send(Msg::Entry(line)).is_err() {
            tracing::debug!("activity entry dropped: writer queue full or closed");
        }
    }

    /// Waits until everything queued so far is written (or dropped). For tests and shutdown.
    pub fn flush(&self) {
        let Some(tx) = &self.tx else { return };
        let (ack_tx, ack_rx) = mpsc::sync_channel(1);
        if tx.send(Msg::Flush(ack_tx)).is_ok() {
            let _ = ack_rx.recv();
        }
    }

    /// Entries newest first, at most `limit`, with `ts_ms >= since_ms` and of `kind` when given.
    /// Reads `activity.jsonl`, then `.1`, `.2`, `.3`, line by line, keeping only the newest
    /// matching entries and stopping once `limit` is reached; lines that do not parse, or a
    /// newer `format`, are skipped.
    ///
    /// This does blocking file I/O: callers must run it off the async runtime
    /// (`spawn_blocking`). It takes no lock against the writer thread, so a read that overlaps
    /// a rotation may list an entry twice or miss one for that one request (best effort).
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
        let mut entries: Vec<ActivityEntry> = Vec::new();
        for f in &files {
            let want = limit.saturating_sub(entries.len());
            if want == 0 {
                break;
            }
            let Ok(file) = std::fs::File::open(f) else {
                continue;
            };
            let mut reader = BufReader::new(file);
            let mut tail: VecDeque<ActivityEntry> = VecDeque::with_capacity(want.min(1024));
            let mut line = Vec::new();
            loop {
                line.clear();
                match reader.read_until(b'\n', &mut line) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {}
                }
                let Ok(e) = serde_json::from_slice::<ActivityEntry>(&line) else {
                    continue;
                };
                if e.format > FORMAT
                    || since_ms.is_some_and(|s| e.ts_ms < s)
                    || kind.is_some_and(|k| e.kind != k)
                {
                    continue;
                }
                if tail.len() == want {
                    tail.pop_front();
                }
                tail.push_back(e);
            }
            entries.extend(tail.into_iter().rev());
        }
        ActivityReport {
            api_version: lemusync_api::API_VERSION,
            entries,
        }
    }
}

/// The daemon's serve hooks: answers `Request::Activity` from the log (D67), runs the blocking
/// read off the async runtime, and leaves every other request to the service.
pub struct ActivityHooks {
    log: Arc<ActivityLog>,
}

impl ActivityHooks {
    #[must_use]
    pub fn new(log: Arc<ActivityLog>) -> Self {
        Self { log }
    }
}

impl lemusync_host::Hooks for ActivityHooks {
    fn before<'a>(&'a self, _: &'a Request) -> lemusync_host::BeforeFuture<'a> {
        Box::pin(async { Ok(None) })
    }
    fn after<'a>(
        &'a self,
        _: &'a Request,
        _: Option<lemusync_host::Ticket>,
    ) -> lemusync_host::HookFuture<'a> {
        Box::pin(async {})
    }
    fn answer<'a>(&'a self, req: &'a Request) -> lemusync_host::AnswerFuture<'a> {
        let Request::Activity {
            limit,
            since_ms,
            kind,
        } = req
        else {
            return Box::pin(async { None });
        };
        let (log, limit, since_ms, kind) = (
            Arc::clone(&self.log),
            usize::try_from((*limit).min(MAX_LIMIT)).unwrap_or(0),
            *since_ms,
            *kind,
        );
        Box::pin(async move {
            let read = tokio::task::spawn_blocking(move || log.read(limit, since_ms, kind)).await;
            Some(match read {
                Ok(report) => Response::Activity(report),
                Err(e) => Response::Error(ErrorBody {
                    code: "internal".to_owned(),
                    message: format!("activity read failed: {e}"),
                    detail: None,
                }),
            })
        })
    }
}

fn write_loop(rx: &mpsc::Receiver<Msg>, path: &Path, max: u64, keep: usize) {
    let mut file: Option<RotatingFile> = None;
    while let Ok(msg) = rx.recv() {
        match msg {
            Msg::Flush(ack) => {
                let _ = ack.send(());
            }
            Msg::Entry(line) => {
                let result = (|| {
                    if file.is_none() {
                        file = Some(RotatingFile::open(path, max, keep)?);
                    }
                    match file.as_mut() {
                        Some(f) => f.write_record(&line),
                        None => Ok(()),
                    }
                })();
                if let Err(e) = result {
                    file = None;
                    tracing::debug!("activity entry dropped: {e}");
                }
            }
        }
    }
}

/// At most `FIELD_CAP` chars, cut on a char boundary.
fn cap(s: &str) -> String {
    s.chars().take(FIELD_CAP).collect()
}

/// Replaces tokens that look like absolute paths (`/x`, `~/x`, `C:\x`, `C:/x`) with `<path>`
/// (B2: the log never carries paths).
fn scrub_paths(s: &str) -> String {
    fn is_path(tok: &str) -> bool {
        let t = tok.trim_start_matches(['"', '\'', '(', '[', '=', '<']);
        let b = t.as_bytes();
        t.starts_with('/')
            || t.starts_with("~/")
            || (b.len() >= 3
                && b[0].is_ascii_alphabetic()
                && b[1] == b':'
                && matches!(b[2], b'\\' | b'/'))
    }
    s.split_whitespace()
        .map(|t| if is_path(t) { "<path>" } else { t })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn log(dir: &Path) -> ActivityLog {
        ActivityLog::new(dir)
    }

    fn read(
        l: &ActivityLog,
        limit: usize,
        since: Option<u64>,
        kind: Option<ActivityKind>,
    ) -> ActivityReport {
        l.flush();
        l.read(limit, since, kind)
    }

    fn e(kind: ActivityKind, ts: u64) -> ActivityEntry {
        new_entry(kind, ts)
    }

    #[test]
    fn newest_first_with_limit() {
        let d = tempfile::tempdir().unwrap();
        let l = log(d.path());
        for i in 1..=5 {
            l.append(e(ActivityKind::Sync, i));
        }
        let r = read(&l, 3, None, None);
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
        let c = read(&l, 10, None, Some(ActivityKind::Conflict));
        assert_eq!(c.entries.len(), 2);
        assert!(c.entries.iter().all(|x| x.kind == ActivityKind::Conflict));
        let s = read(&l, 10, Some(3), None);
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
        l.flush();
        assert!(path.exists());
        for n in 1..=3 {
            assert!(d.path().join(format!("{FILE_NAME}.{n}")).exists());
        }
        assert!(!d.path().join(format!("{FILE_NAME}.4")).exists());
        let r = read(&l, 100, None, None);
        assert_eq!(r.entries[0].ts_ms, 40);
        assert!(r.entries.len() > 5 && r.entries.len() < 40);
        let ts: Vec<_> = r.entries.iter().map(|x| x.ts_ms).collect();
        assert!(ts.windows(2).all(|w| w[0] > w[1]), "{ts:?}");
    }

    #[test]
    fn unwritable_dir_drops_the_entry_then_recovers() {
        let d = tempfile::tempdir().unwrap();
        let blocker = d.path().join("file");
        std::fs::write(&blocker, b"x").unwrap();
        let l = ActivityLog::new(&blocker.join("sub"));
        l.append(e(ActivityKind::Error, 1));
        assert_eq!(read(&l, 10, None, None).entries.len(), 0);
        // A good path still works for a fresh log (and the dropped write did not panic the writer).
        let good = log(d.path());
        good.append(e(ActivityKind::Error, 2));
        assert_eq!(read(&good, 10, None, None).entries.len(), 1);
        // The same log recovers once the path becomes usable.
        std::fs::remove_file(&blocker).unwrap();
        l.append(e(ActivityKind::Error, 3));
        assert_eq!(read(&l, 10, None, None).entries.len(), 1);
    }

    #[test]
    fn limit_combines_with_kind_filter() {
        let d = tempfile::tempdir().unwrap();
        let l = log(d.path());
        for i in 1..=6 {
            let k = if i % 2 == 0 {
                ActivityKind::Error
            } else {
                ActivityKind::Sync
            };
            l.append(e(k, i));
        }
        let r = read(&l, 2, None, Some(ActivityKind::Error));
        assert_eq!(
            r.entries.iter().map(|x| x.ts_ms).collect::<Vec<_>>(),
            [6, 4]
        );
    }

    #[test]
    fn all_text_fields_are_redacted() {
        let d = tempfile::tempdir().unwrap();
        let l = log(d.path());
        let mut entry = e(ActivityKind::Error, 1);
        let secret = Some("password=hunter2zz".to_owned());
        entry.game = secret.clone();
        entry.player = secret.clone();
        entry.emulator = secret.clone();
        entry.detail = secret;
        l.append(entry);
        let r = read(&l, 1, None, None);
        let got = &r.entries[0];
        for f in [&got.game, &got.player, &got.emulator, &got.detail] {
            assert!(!f.as_deref().unwrap().contains("hunter2zz"));
        }
    }

    #[test]
    fn paths_are_scrubbed_and_fields_capped() {
        let d = tempfile::tempdir().unwrap();
        let l = log(d.path());
        let mut entry = e(ActivityKind::Error, 1);
        entry.detail =
            Some("cannot read /home/me/saves/a.sav or ~/x and C:\\Users\\me\\s ok".into());
        entry.game = Some("é".repeat(1000));
        l.append(entry);
        let r = read(&l, 1, None, None);
        assert_eq!(
            r.entries[0].detail.as_deref(),
            Some("cannot read <path> or <path> and <path> ok")
        );
        assert_eq!(
            r.entries[0].game.as_ref().unwrap().chars().count(),
            FIELD_CAP
        );
    }

    #[cfg(unix)]
    #[test]
    fn log_file_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let l = log(d.path());
        l.append(e(ActivityKind::Sync, 1));
        l.flush();
        let m = std::fs::metadata(d.path().join(FILE_NAME)).unwrap();
        assert_eq!(m.permissions().mode() & 0o777, 0o600);
    }

    #[test]
    fn full_queue_drops_without_blocking() {
        let d = tempfile::tempdir().unwrap();
        let l = log(d.path());
        for i in 0..5000 {
            l.append(e(ActivityKind::Sync, i));
        }
        l.flush();
        assert!(l.read(10_000, None, None).entries.len() <= 5000);
    }

    #[test]
    fn malformed_unknown_and_newer_lines_are_skipped() {
        let d = tempfile::tempdir().unwrap();
        let l = log(d.path());
        l.append(e(ActivityKind::Sync, 1));
        l.flush();
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(d.path().join(FILE_NAME))
            .unwrap();
        writeln!(f, "not json").unwrap();
        writeln!(f, r#"{{"format":1,"ts_ms":5,"kind":"weird"}}"#).unwrap();
        writeln!(f, r#"{{"format":2,"ts_ms":6,"kind":"sync"}}"#).unwrap();
        drop(f);
        l.append(e(ActivityKind::Sync, 7));
        l.flush();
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
        let r = read(&l, 1, None, None);
        assert!(
            !r.entries[0]
                .detail
                .as_deref()
                .unwrap()
                .contains("abc123secret")
        );
    }

    #[tokio::test]
    async fn an_activity_request_is_answered_from_the_log() {
        use lemusync_api::Request;
        use lemusync_host::Hooks;
        let d = tempfile::tempdir().unwrap();
        let l = std::sync::Arc::new(log(d.path()));
        l.append(e(ActivityKind::Sync, 1));
        l.append(e(ActivityKind::Conflict, 2));
        l.append(e(ActivityKind::Conflict, 3));
        l.flush();
        let hooks = ActivityHooks::new(l);
        let ask = |limit, since_ms, kind| Request::Activity {
            limit,
            since_ms,
            kind,
        };
        let got = |r: Option<lemusync_api::Response>| match r {
            Some(lemusync_api::Response::Activity(a)) => a,
            other => panic!("not an activity answer: {other:?}"),
        };
        let all = got(hooks.answer(&ask(10, None, None)).await);
        assert_eq!(all.entries.len(), 3);
        let c = got(hooks.answer(&ask(5, None, Some(ActivityKind::Sync))).await);
        assert_eq!(c.entries.iter().map(|x| x.ts_ms).collect::<Vec<_>>(), [1]);
        let s = got(hooks.answer(&ask(10, Some(2), None)).await);
        assert_eq!(s.entries.len(), 2);
        assert!(hooks.answer(&Request::Status).await.is_none());
    }

    #[tokio::test]
    async fn a_request_never_returns_more_than_max_limit() {
        use lemusync_api::Request;
        use lemusync_host::Hooks;
        let d = tempfile::tempdir().unwrap();
        let l = std::sync::Arc::new(log(d.path()));
        for i in 0..u64::from(MAX_LIMIT) + 50 {
            l.append(e(ActivityKind::Sync, i));
            if i % 200 == 0 {
                l.flush(); // keep the bounded queue from dropping entries
            }
        }
        l.flush();
        let r = ActivityHooks::new(l)
            .answer(&Request::Activity {
                limit: u32::MAX,
                since_ms: None,
                kind: None,
            })
            .await;
        let Some(lemusync_api::Response::Activity(a)) = r else {
            panic!("{r:?}")
        };
        assert_eq!(a.entries.len(), MAX_LIMIT as usize);
    }
}
