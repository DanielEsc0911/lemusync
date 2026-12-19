# Activity

> **Status:** Draft · **Related:** [rules](../../rules.md) (B3, B1, P6), [navigation](navigation.md#destinations), [status-and-notifications](status-and-notifications.md), [config-and-cli](../config-and-cli.md#commands), [decisions](../../decisions.md#d67-the-activity-log-is-written-by-the-daemon-from-the-event-bus-off-the-save-path-2026-12-19) · **Code:** —

## Purpose
The Activity destination shows what happened on this device: syncs, conflicts, restores, resolutions and errors, newest first. `lemusync activity` shows the same list (P5).

## Read model
- Source: a local, append-only JSONL log written by the daemon from its Event bus, best-effort and off the save path ([D67](../../decisions.md#d67-the-activity-log-is-written-by-the-daemon-from-the-event-bus-off-the-save-path-2026-12-19)). It is not synced: each device shows its own activity.
- Entry fields: `format` (1), `ts_ms`, `kind` (`sync`, `conflict`, `restore`, `resolve`, `error`), `emulator`, `game`, `player` and `device` when the entry has one, a short `detail` and a stable `code` for errors. No save contents, paths outside grants or secrets are logged (B2).
- A reader skips a line it cannot parse and ignores an unknown `kind` or a newer `format` (B1, D45).
- The list is fetched when the screen opens, after an action and when `last_sync_ms` changes; no polling.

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
- Whether `TransferProgress` is summarized as one `sync` entry per stream or per run.
