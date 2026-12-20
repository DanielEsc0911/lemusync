# Activity

> **Status:** Draft · **Related:** [rules](../../rules.md) (B3, B1, P6), [navigation](navigation.md#destinations), [status-and-notifications](status-and-notifications.md), [config-and-cli](../config-and-cli.md#commands), [decisions](../../decisions.md#d67-the-activity-log-is-written-by-the-daemon-from-the-event-bus-off-the-save-path-2026-12-19) · **Code:** `crates/api/src/lib.rs` (wire shapes), `crates/cli/src/activity_cmd.rs`, `crates/host/src/serve.rs` (`Hooks::answer`), `crates/daemon/src/activity.rs`, `crates/daemon/src/run.rs` (`activity_for`), `app/lib/screens/activity/` (screen, controller), `app/lib/design/components/activity_list.dart`

## Purpose
The Activity destination shows what happened on this device: syncs, conflicts, restores, resolutions and errors, newest first. `lemusync activity` shows the same list (P5).

## Read model
- Source: a local, append-only JSONL log written by the daemon from its Event bus, best-effort and off the save path ([D67](../../decisions.md#d67-the-activity-log-is-written-by-the-daemon-from-the-event-bus-off-the-save-path-2026-12-19)). It is not synced: each device shows its own activity.
- Entry fields: `format` (1), `ts_ms`, `kind` (`sync`, `conflict`, `restore`, `resolve`, `error`), `emulator`, `game`, `player` and `device` when the entry has one, a short `detail` and a stable `code` for errors. No save contents, paths outside grants or secrets are logged (B2).
- A reader skips a line it cannot parse and ignores an unknown `kind` or a newer `format` (B1, D45).
- The list is fetched when the screen opens, after an action and when `last_sync_ms` changes; no polling.

## As built (Task 4)
- `ActivityLog` hands each entry to a dedicated writer thread through a bounded queue (256, `try_send`): the daemon's event loop does no file I/O, and a full queue drops the entry (debug log). The writer appends to `<data>/activity.jsonl` (5 MiB, 3 old files, via the daemon log's `RotatingFile`); on unix the files are created with mode 0600 (this is in the shared `RotatingFile` open, so the text log gets it too). Dropping the log closes the queue and detaches the thread, which writes what is queued and ends; it is never joined, so a write stuck on a stalled disk cannot hold up daemon shutdown, and entries still queued at exit may be lost.
- `read(limit, since_ms, kind)` returns `ActivityReport { api_version, entries }` newest first. It reads `activity.jsonl`, then `.1` to `.3`, line by line, keeps only the newest matching entries and stops once `limit` is reached. It does blocking I/O, so callers run it in `spawn_blocking` (Task 5). The wire shapes (`ActivityReport`, `ActivityEntry`, `ActivityKind`) live in `lemusync-api`.
- Read race: the reader takes no lock against the writer, so a read that overlaps a rotation may list an entry twice or miss one for that one request. Best effort by design.
- Sources actually used: `ConflictDetected` (`conflict`), `Error` (`error`: code + redacted message), and `StatusChanged` plus `TransferProgress` for `sync`. A `sync` entry is written when the engine's `last_sync_ms` changes and at least one stream reported an uploading or downloading `TransferProgress` since the previous change; its `ts_ms` is that `last_sync_ms`. Idle runs (only `checking`) log nothing, and a persisted `last_sync_ms` at startup logs nothing. With exactly one transferring stream the entry carries its player, emulator and game. `restore` and `resolve` have no event yet and are not written; `SessionChanged` is not logged. A lagged event bus loses entries (debug log with the count).
- Text hygiene: every text field goes through `redact` and is capped at 256 chars; in `detail`, tokens that start with `/`, `~/` or a drive letter (`C:\`, `C:/`) become `<path>` (`redact` does not strip paths).
- V-3D-1 holds by construction: the writer is the daemon's activity thread, fed from the event loop, and the engine has no log I/O. Tests: append/read/limit, limit with kind filter, since filter, rotation (3 old files), unwritable path dropped then recovered, malformed/unknown/newer lines skipped, redaction of all fields, path scrub and cap, 0600, full queue, event to entry (idle vs transfer sync, startup). The 0600 test and the transfer-phase check were mutated and fail a test.

## As built (Task 5)
- Wire: `Request::Activity { limit, since_ms, kind }` (`{"cmd":"activity",...}`, optional fields serialize as `null`) and `Response::Activity(ActivityReport)` (`{"ok":"activity","data":...}`). `api_version` stays 1 (additive, like `devices`).
- Dispatch (D67, B1): the daemon answers it, not the engine. `lemusync_host::Hooks` has a new `answer(req)` method (default: none) that the serve loop asks before running a request on the service. The daemon's `ActivityHooks` answers `Activity` by running `ActivityLog::read` in `spawn_blocking`. The engine's `remote.rs` lists `Activity` among the requests it does not serve, so a host without the hook (Android's bridge host, an embedded engine) answers `bad_request` ("not an engine request") and never reads the file; the CLI never reaches that path, it refuses first (below). The hook answer is bounded by the same timeout as `before`: a read stalled past it refuses as `busy`. One request returns at most 1000 entries (`MAX_LIMIT`; a larger `limit` is clamped), so a response stays small (B3).
- CLI: `lemusync activity [--json] [--since <dur>] [--kind sync|conflict|restore|resolve|error] [--limit N]` (default limit 50, 1–1000; anything else is a usage error, exit 2). `--since` uses the same duration syntax as `pause --for` (`30m`, `2h`, `7d`, `1h30m`; at most 30 days) and means "this long ago". Human output is one line per entry, newest first: `<ago> · <kind> [· game] [· player] [· detail] [· code]`, localized (en, es), with the shared `ago` helper (`crates/cli/src/timefmt.rs`). Log text is stripped of control characters before printing (B2).
- No daemon: the command fails with the existing `daemon_not_running` usage error (exit 2) and says to start it with `lemusync service start`. Rationale: only the daemon writes the log, so a file read without it would show a log that nothing is updating, and moving the reader into a lower crate would add file-log I/O to a layer that has none (B1, KISS). Revisit if headless use needs offline history.
- Tests: wire goldens (incl. null fields), CLI registration and localized help, no-daemon error, human output in en and es (and empty), and a daemon test that `Request::Activity` returns the entries the log holds, with limit, kind and since. Mutation (kind not passed through) fails the daemon test. Serve-loop tests: a hook answer reaches the client without `before`/`after` or the engine, the connection keeps working, and a stalled answer is `busy`; the daemon clamps `limit` to 1000 (mutation: without the clamp the test fails); the CLI rejects `--limit 0` and `1001`.

## As built (Task 13, UI)
- Screen (`app/lib/screens/activity/activity_screen.dart`) inside `ConnectionGate`: filter chips (All, Sync, Conflict, Restore, Error; Restore is shown although nothing writes `restore` yet, and its empty state says "Nothing matches this filter") over a newest-first list. `ActivityController` (own file) holds the filter and the last answer; it asks for 100 entries with the chosen `kind` and drops stale answers. The time filter of the CLI (`--since`) is not in the UI yet (YAGNI).
- Fetched on open, on a filter change, on Retry and when `last_sync_ms` changes; never polled, and not while the daemon is unreachable (the gate shows the cached screen under the stale banner or its own offline state). A failed fetch after a good list keeps the list.
- Text by kind (`sync` "Synced", `conflict`, `restore`, `resolve`) and, for `error`, by code (`backend_offline`, `backend_auth`, `backend_quota`, `backend`, `sync_timeout`; any other code reads "Error: <code>"). Second line is "game · player" when present; third is the relative time (`relative`, shared with Home). `detail` and `device` are not shown (detail is raw daemon text; device is empty today). Load failure: "Couldn't load activity", the code, the `lemusync logs` line and Try again; the raw message is never shown.
- `ActivityList` (design component) takes preformatted `ActivityRow`s (status colour, icon, title, subtitle, when), builds lazily (`ListView.separated`), one semantics node per row "title, subtitle, when". Icon and title carry the kind, never colour alone.
- Tests: controller and screen against `FakeDaemonLink` (kinds, filter re-fetch, empty, filtered empty, error with code and Retry, refetch on `last_sync_ms` only, offline, es, 200 % text, semantics) and goldens (compact, medium, expanded; es; empty; error).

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
