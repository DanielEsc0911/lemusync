# Android

> **Status:** Draft · **Related:** [rules](../../rules.md) (B3, P4, F1), [architecture §Process model](../architecture.md#process-model), [status-and-notifications §Android](../ui/status-and-notifications.md#android), [emulator-profiles](../emulator-profiles.md), [reliability](../reliability.md) · **Code:** `app/android/` (planned)

## Purpose
Android is the most common portable emulation platform. It also restricts file access and background work the most. This spec covers how LemuSync works within those limits.

## Baseline
- `minSdk` 26 (Android 8.0), `targetSdk` latest stable. Features above `minSdk` are detected at runtime.
- The engine runs in the app process through the `bridge` cdylib. Kotlin calls it via UniFFI; Dart via FRB ([D4](../../decisions.md#d4-mobile-one-engine-in-the-app-process-two-thin-bindings-2026-10-07)).
- File access goes through a `SaveFs` abstraction: direct paths where allowed, Storage Access Framework (SAF) tree URIs otherwise.

## Storage access
| Location | Access | Notes |
|---|---|---|
| Public shared storage (e.g., `/storage/emulated/0/RetroArch`) | SAF tree grant, or "All files access" (`MANAGE_EXTERNAL_STORAGE`) | Play only allows All-files access for qualifying app types. Backup/sync qualification must be verified (SP3). F-Droid/GitHub builds can offer it freely |
| SD cards / USB | SAF tree grant | Persistable permissions |
| `Android/data/<other app>` | **Not accessible** to other apps on Android 11+ (and SAF blocks it on 13+) | Users must switch the emulator to a public folder (this applies only to emulators without a documents provider; see [Folder access](#folder-access)). Profiles' `recommend` explains how per emulator |

SAF is slow for large trees, so only the specific save subtrees are scanned.

Emulators whose folder has a documents provider (Dolphin, [D63](../../decisions.md#d63-android-reaches-an-emulators-folder-through-saf-via-a-private-mirror-writes-into-that-folder-need-the-users-apply-2026-11-29)) are reached through the mirror in [Folder access](#folder-access) instead.

## Engine host
The app hosts the engine service on `<filesDir>/run/daemon.sock` through `lemusync_ipc::Server::bind` (directory `0700`, socket `0600`, peer-UID check), the same protocol and `link` client as desktop ([D62](../../decisions.md#d62-on-android-the-app-hosts-the-engine-service-on-an-app-private-socket-2026-11-29)). It is not a network port ([B2](../../rules.md#b2-security-first-no-backdoors-no-exploits)). The service runs with its folder watcher, process poller and scheduled syncs off (`ServiceConfig.background = false`): every sync is a request, so every sync passes the mirror hooks. The connection loop is the `host` crate, shared with the daemon ([architecture §Layers](../architecture.md#layers)).

## Folder access
The engine sees plain paths (`<filesDir>/trees/<emulator>/`); only the profile's `mirror` subtrees are copied ([D63](../../decisions.md#d63-android-reaches-an-emulators-folder-through-saf-via-a-private-mirror-writes-into-that-folder-need-the-users-apply-2026-11-29)).
- **Pull** (folder → mirror) runs before every request that reads or writes saves. It never writes the folder.
- **Apply** (mirror → folder) runs only from an explicit user action that first says "Close Dolphin first" (Android cannot see whether Dolphin runs). It writes a file only if the folder's copy still has the baseline's bytes, through a journaled temp-then-replace, and never deletes in the folder in this phase.
- A file Dolphin changed while the mirror also holds a newer engine version keeps Dolphin's bytes. Both versions are first copied to `<filesDir>/data/mirror-backup/<ms>/` and the report lists the path ("kept Dolphin's save"). The other version is in the remote history, so nothing is lost; a real conflict is Phase 4b.
- A `SaveFs` rewrite of the engine is rejected for now (P1).
- **As built (Task 5).** `crates/host/src/mirror/`: `TreeFs` (the folder; Kotlin implements it over SAF in Task 9, `FakeTree` in tests), `Mirror::{pull, pending, apply}`, and `baseline.json` (`{size, mtime_ms, sha256}` per path, written with `fsx::write_atomic`, one record updated per path that succeeded). Hashes are SHA-256 (`sha2`, already in the workspace). The folder side is always hashed, never trusted by mtime, until V-AND-10. No baseline file (first run or lost) means the folder is copied over the mirror and nothing is pushed; `apply` without a baseline does nothing. Every path the folder reports is untrusted: plain components only (no leading `/`, `..`, `.`, empty, `\` or NUL) and under a profile `mirror` subtree, else skipped and logged. Caps: 10 000 files per `list` and 64 MiB per file (or the profile's `max_file_mb` if smaller); over a cap the run fails before anything is written. Mirror paths go through `fsx::ensure_no_symlinks`; `Mirror::new` rejects an unsafe scope entry and a `mirror_dir`, `state_dir` or backup dir that is a symlink, and a stray symlink or odd name inside the mirror fails only that entry. **Empty-listing guard:** if a scope's `list` returns nothing while the baseline has records under it, nothing is deleted and each such path goes to `Report::failed` as `folder_empty`. **Deletions:** a mirror file is never removed without first being copied to the backup dir as `<path>.deleted`, and at most 50 per pull; over that none happen and all are reported as `too_many_deletions`. **`failed`:** `Report::failed` lists `(path, kind)` (`folder_empty`, `too_many_deletions`, `changed_during_pull`, `changed_during_apply`, `backup_failed`, `symlink`, `unsafe_name`, `io`); `pull` and `apply` return Ok on per-path failures. The scan keeps only each file's hash; `pull_one` re-reads and verifies it. Apply re-reads the folder's file before the replace and backs its bytes up as `<path>.emulator`; a failed `replace` leaves its temp (`.lemusync-<name sha8>-<nonce>.tmp`) for Task 6's recovery. With no baseline, a differing mirror file is backed up (`.emulator`, `.mirror`) before the folder's bytes overwrite it. **Backups** go to `<state_dir>/mirror-backup/<ms>-<n>/<path>.{emulator,mirror,deleted}`, one directory per run (`state_dir` = `<filesDir>/data`); only the newest 20 run directories are kept. **Idle requirement:** `pull` and `apply` must run while the engine is idle; the Android host serialises them with the engine through one mutex (Task 8). `pending()` lists only mirror files `apply` would write. Apply uses a plain `write_new` + `replace` for now; the journal and recovery arrive in Task 6.
- **As built (Task 6): journaled apply and recovery.** Per file: (1) `<filesDir>/data/write-journal.json` `{tmp, target, sha256}` is written atomically before anything touches the folder, (2) `write_new(tmp)`, (3) `replace(tmp, target)`, (4) the baseline record is updated and saved, (5) the journal is removed. One journal, because apply is sequential. `Mirror::recover()` runs at the start of `pull` and `apply`: a `tmp` whose bytes hash to the journal's sha256 is finished (the replaced bytes are backed up first, and only when the folder's file is still the baseline's or is missing; if the emulator changed it, the temp is dropped and the target kept); a missing or partial `tmp` is deleted and the target left alone. A missing target with only a partial `tmp` has its baseline record dropped, so the path is pending and the next apply writes it again from the mirror. A target that already holds the new bytes just gets its record updated. Then every `.lemusync-*.tmp` in scope that no journal names is deleted. A journal that cannot be read or parsed, or that names a path outside the scope, is kept and reported in `Report::failed` with kind `recover`; nothing is swept and `apply` does nothing until it is resolved. A `write_new` that reports `AlreadyExists` leaves the existing file alone and drops the journal. **One live journal stops the run:** once a write leaves its journal (a failed `replace`, or a failed baseline save after it), `apply` stops at that file, still saves the baseline and prunes backups, and leaves the remaining paths untouched (not in `failed`); the next `apply` runs `recover()` first and continues. If `recover` fails and keeps the journal, `pull` leaves the journal's target out of its run (a missing target is not read as a deletion) and reports it in `failed` as `recover_pending`. `recover` re-reads the target right before the `replace` and, if the emulator wrote it meanwhile, drops our temp and keeps the target. Only temp names exactly like ours (`.lemusync-<8 hex>-<hex>.tmp`) are swept, and a journal must have `tmp != target`, a non-temp target and a 64-digit hex sha256. An unreadable folder keeps `apply` blocked (journal kept) until the provider recovers.

## First build scope
([D64](../../decisions.md#d64-scope-of-the-first-android-build-2026-11-29).) S3-compatible storage only in the Storage step. Dolphin GameCube only. Sync runs while the app is open: on start, on resume and from **Sync now**. No foreground service, WorkManager, launching or process detection yet (Phase 4b). Home's not-set-up state hides its CLI lines.

## Background work
| Need | Mechanism |
|---|---|
| Play session (launcher mode) | Launch the emulator via intent. Foreground service while pulling/pushing. Detect return via our activity resuming, or usage access if the user grants it (optional) |
| Active transfers | Foreground service type `dataSync`. On Android 15+ it's limited to 6 h per 24 h, which is plenty for short transfers. The limit resets when the user opens the app |
| Large user-initiated transfers | User-initiated data transfer jobs (Android 14+) |
| Periodic checks | WorkManager periodic work (minimum interval 15 min) |
| Reliability | Ask for battery-optimisation exemption with an explanation. Show OEM-specific guidance (Xiaomi autostart, Samsung "sleeping apps") through `doctor` and onboarding |

## Native integrations
Live Updates (Android 16+; Now Bar on One UI 8; Super Island on HyperOS 3 global) · ongoing progress notification (older versions) · Quick Settings tile · app shortcuts · later a widget. Details in [status-and-notifications §Android](../ui/status-and-notifications.md#android).

## Emulators to inventory (SP3)
RetroArch, Dolphin, DuckStation, PPSSPP, Azahar, melonDS, DraStic, NetherSX2/ARMSX2, Eden/Citron, Cemu (Android port), Vita3K, Lemuroid. For each: save path, whether it's user-movable, launch intent and extras, and its tier.

## Distribution
Now: GitHub Releases APKs (one per ABI) signed with the maintainer's own release key ([D23](../../decisions.md#d23-distribution-before-store-accounts-2026-10-07)). Later: Google Play (AAB, once a Play account exists), F-Droid (reproducible build from source: Flutter + Rust NDK, Verify). Test devices: [testing §Device lab](../testing.md#device-lab).

## Verify
- **V-AND-1** All-files-access eligibility on Play for a save-sync app (SP3).
- **V-AND-2** Emulator inventory above (SP3). The SP3 pass on the Galaxy A25 (including DraStic and melonDS) is pending, deferred by the maintainer on 2026-10-08.
- **V-AND-3** Launch intents with a game path for each emulator (SP3).
- **V-AND-4** Live Update promotion rules and OEM rendering (SP4).
- **V-AND-5** F-Droid build of a Flutter + Rust app (Phase 4).
- **V-AND-6** An app can bind a Unix socket in its files dir under SELinux (Phase 4a Task 15).
- **V-AND-7** Dolphin for Android exposes its user folder through a documents provider that `ACTION_OPEN_DOCUMENT_TREE` can grant, with create, delete and rename (Phase 4a Task 15).
- **V-AND-8** Dolphin for Android's default GameCube slot A is a GCI folder at `GC/<region>/Card A` in that user folder (Phase 4a Task 15).
- **V-AND-9** Reconcile time for Dolphin's `GC` subtree over SAF (budget 1 s unchanged) (Phase 4a Task 15).
- **V-AND-10** Dolphin's provider updates `COLUMN_LAST_MODIFIED` on every save write (Phase 4a Task 15).
- **V-AND-11** The engine and bridge build for the three Android targets with the host (Phase 4a Task 8).
- **V-AND-12** SAF `replace` (delete then rename) is not atomic, so a crash or a concurrent emulator write between the check and the rename can lose the emulator's newest bytes; the backup (`.emulator`) is the only copy. Accepted, no spike: Task 15 measures nothing for this.
