# Activity

> **Status:** Draft · **Related:** [rules](../../rules.md) (B3, B1, P6), [navigation](navigation.md#destinations), [status-and-notifications](status-and-notifications.md), [config-and-cli](../config-and-cli.md#commands), [decisions](../../decisions.md#d67-the-activity-log-is-written-by-the-daemon-from-the-event-bus-off-the-save-path-2026-12-19) · **Code:** `crates/daemon/src/activity.rs`, `crates/daemon/src/run.rs` (`activity_for`)

## Purpose
The Activity destination shows what happened on this device: syncs, conflicts, restores, resolutions and errors, newest first. `lemusync activity` shows the same list (P5).

## Read model
- Source: a local, append-only JSONL log written by the daemon from its Event bus, best-effort and off the save path ([D67](../../decisions.md#d67-the-activity-log-is-written-by-the-daemon-from-the-event-bus-off-the-save-path-2026-12-19)). It is not synced: each device shows its own activity.
- Entry fields: `format` (1), `ts_ms`, `kind` (`sync`, `conflict`, `restore`, `resolve`, `error`), `emulator`, `game`, `player` and `device` when the entry has one, a short `detail` and a stable `code` for errors. No save contents, paths outside grants or secrets are logged (B2).
- A reader skips a line it cannot parse and ignores an unknown `kind` or a newer `format` (B1, D45).
- The list is fetched when the screen opens, after an action and when `last_sync_ms` changes; no polling.

## As built (Task 4)
- `ActivityLog` hands each entry to a dedicated writer thread through a bounded queue (256, `try_send`): the daemon's event loop does no file I/O, and a full queue drops the entry (debug log). The writer appends to `<data>/activity.jsonl` (5 MiB, 3 old files, via the daemon log's `RotatingFile`); on unix the files are created with mode 0600 (this is in the shared `RotatingFile` open, so the text log gets it too). Dropping the log closes the queue and detaches the thread, which writes what is queued and ends; it is never joined, so a write stuck on a stalled disk cannot hold up daemon shutdown, and entries still queued at exit may be lost.
- `read(limit, since_ms, kind)` returns `ActivityReport { api_version, entries }` newest first. It reads `activity.jsonl`, then `.1` to `.3`, line by line, keeps only the newest matching entries and stops once `limit` is reached. It does blocking I/O, so callers run it in `spawn_blocking` (Task 5). `ActivityReport` lives in the daemon crate until Task 5 decides its wire home.
- Read race: the reader takes no lock against the writer, so a read that overlaps a rotation may list an entry twice or miss one for that one request. Best effort by design.
- Sources actually used: `ConflictDetected` (`conflict`), `Error` (`error`: code + redacted message), and `StatusChanged` plus `TransferProgress` for `sync`. A `sync` entry is written when the engine's `last_sync_ms` changes and at least one stream reported an uploading or downloading `TransferProgress` since the previous change; its `ts_ms` is that `last_sync_ms`. Idle runs (only `checking`) log nothing, and a persisted `last_sync_ms` at startup logs nothing. With exactly one transferring stream the entry carries its player, emulator and game. `restore` and `resolve` have no event yet and are not written; `SessionChanged` is not logged. A lagged event bus loses entries (debug log with the count).
- Text hygiene: every text field goes through `redact` and is capped at 256 chars; in `detail`, tokens that start with `/`, `~/` or a drive letter (`C:\`, `C:/`) become `<path>` (`redact` does not strip paths).
- V-3D-1 holds by construction: the writer is the daemon's activity thread, fed from the event loop, and the engine has no log I/O. Tests: append/read/limit, limit with kind filter, since filter, rotation (3 old files), unwritable path dropped then recovered, malformed/unknown/newer lines skipped, redaction of all fields, path scrub and cap, 0600, full queue, event to entry (idle vs transfer sync, startup). The 0600 test and the transfer-phase check were mutated and fail a test.

## Filters and edge cases
- Filters: by `kind` and by time (`--since <dur>`, as `1h`, `30m`, `7d`); the UI offers the same two.
- Empty log: an empty state with the CLI line `lemusync activity`.
- A failed append loses that entry only; sync is unaffected (B3).
- Rotation (5 MiB, 3 old files) bounds the history; older entries are gone.
- Text is localized by `kind` and `code` (P6); the raw detail is secondary.

## Verify
- A conflict, a restore and an error each produce one entry; a write failure never fails a sync.
- Filters return the same entries in the CLI and the UI.
- A log with a corrupt line and a newer `format` entry still lists the rest.

## Open questions
- Whether a run with several transferring streams should list them (today: one `sync` entry without game fields).
