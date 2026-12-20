# Phase 3d, Settings · Activity · Devices · polish · packaging

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking. Also follow the project skills: `lemusync-feature` (always), `lemusync-docs` (every task), `lemusync-ui` (Tasks 8–14, 16), `lemusync-backend` (Tasks 2, 6, 10), `lemusync-security` (Tasks 2, 3, 4, 5, 6, 7, 15: store/crypto reads, new config fields, IPC, Flatpak sandbox), `lemusync-emulator-profile` (Task 11).

**Goal:** The last three destinations — **Activity**, **Devices**, **Settings** — plus the **theme override**, the **performance and accessibility pass**, and **Flatpak (SP11) + packaging**, all shipped end to end (F2, no half-wired feature). After 3d the desktop app shows all five destinations of [navigation §Destinations](../../specs/ui/navigation.md#destinations) in order, every flow has its goldens, and the frame budgets are met. This is the last Phase 3 plan and the gate to **M3** ([roadmap](../roadmap.md#phase-3-flutter-app-desktop)): a new user goes from install to first synced save in under 3 minutes unaided. Linux first, no per-OS visual branch.

**Architecture:** Same shape as 3b/3c ([app-shell](../../specs/ui/app-shell.md)): Flutter → FRB → `crates/bridge/src/link/` → `lemusync_ipc::Client` → `lemusyncd`. Unlike 3c, **3d does add engine, protocol and CLI code**: Activity and Devices have no query path today, and the theme/language/notification settings add local config keys. The additions are small and format-versioned (B1): Devices reuses the existing `DeviceRecord` (`crates/engine/src/repo.rs`, written on init/join) and adds one heartbeat field; Activity is a new **local, append-only, best-effort** log that never blocks or fails a sync (B3); Settings reuses the existing `Request::Config(ConfigOp)` path (`crates/api/src/wire.rs`) and adds recognised keys. Every new request is one `Request`/`Response` pair dispatched in `crates/engine/src/remote.rs`, one CLI command, and one bridge call (one short connection each, with a timeout, as `link/calls.rs`). In Dart, the new destinations are bodies on the 3b `AppShell`, each with its own small controller tested against `FakeDaemonLink`.

**Tech Stack:** as 3c (Rust 1.99.0, FRB 2.13.0, Flutter 3.47.6). No new Dart packages. New tooling only in Task 15: `flatpak`/`flatpak-builder` and `appstreamcli` (build host only, not a runtime dependency).

**Spec:** [navigation](../../specs/ui/navigation.md) §Destinations, §Flows (Storage change, Add emulator); [app-shell](../../specs/ui/app-shell.md) §Destinations as built; [design-system](../../specs/ui/design-system.md) §Components, §Accessibility, §Performance; [config-and-cli](../../specs/config-and-cli.md) §Config file, §Commands (`devices`, `config`), §Error codes; [sync-model](../../specs/sync-model.md) §Repo layout (device records), §Leases; [security](../../specs/security.md) §Local IPC, §Cryptography, §File-system confinement; [platforms/desktop](../../specs/platforms/desktop.md) §Packaging, V-DESK-2; [release](../../specs/release.md) §Artifacts; [status-and-notifications](../../specs/ui/status-and-notifications.md); [i18n](../../specs/i18n.md) §Terminology. Read only the sections a task names.

## Decisions for the maintainer (Task 1 records the answers)

Proposed defaults, applied unless the maintainer says otherwise (each becomes a `decisions.md` entry in Task 1):

1. **Activity source (D67, proposed).** A new **local, append-only activity log** at `<data>/activity.jsonl`, versioned (`{format:1, ts_ms, kind, …}`), written **by the daemon, entirely outside the engine save path**, by subscribing to the daemon's existing Event bus (`ConflictDetected`, `SessionChanged`, `StatusChanged`, `TransferProgress`: `crates/api/src/wire.rs`) and appending **best-effort**: a failed write is logged and dropped, never blocking or failing a sync (B3, I1–I6 untouched; B1: file-log I/O stays in the daemon, not the engine). It rotates like the text log (5 MiB, 3 old files). Not synced, device-local (P1). Rejected: appending from the engine's sync/restore completions (adds disk-I/O latency and a panic surface to the save path, B3; muddies layering, B1); reconstructing the timeline from every stream's manifests on each open (network cost, P1); reusing the redacted text log (unstructured, not filterable).
2. **Devices "last seen" (D68, proposed).** Bump `DeviceRecord` to `format: 2` adding `last_seen_ms: Option<u64>` with `#[serde(default)]`, refreshed by the daemon on a cheap cadence (on each successful sync, at most once per minute), one small encrypted object write. **This requires a new overwrite method**: today `Repo::put_device` uses `PutMode::CreateOnly` and is idempotent (swallows `AlreadyExists`, repo.rs:517), so it silently no-ops on a refresh. Task 2 adds a `refresh_device`/`put_device_overwrite` that uses `PutMode::Overwrite` with the same `device\0<id>` AAD, exactly as `put_lease` does (repo.rs:445–453). A `format: 1` record (no `last_seen_ms`) reads fine because `#[serde(default)]` fills `None` and the current reads already swallow a parse error and return `None`/skip (repo.rs:506–514) — note there is **no** `FormatProbe` newer-version gate on `DeviceRecord` today (unlike `repo.json`), so a cross-version read degrades to "unknown" rather than being version-gated; Task 2 adds newer-tolerance (ignore unknown-but-forward records) for B1 consistency and states it. Sessions come from live leases (`Request::LeaseStatus` → `Vec<LeaseInfo>`), not the record. Rejected: a separate heartbeat object (more objects, same effect).
3. **New local config keys (D69, proposed).** `ui.theme = "system" | "light" | "dark" | "hc-light" | "hc-dark"` (default `system`), `ui.language = "system" | "en" | "es"` (default `system`), `notifications.enabled = true|false` and `notifications.<class> = true|false` for the status classes in [status-and-notifications](../../specs/ui/status-and-notifications.md). Per device, in `config.toml`, validated and hot-reloaded like the rest (config-and-cli §Config file). The CLI reaches them through `config get/set/unset` (P5). Rejected: a separate UI-settings file (two config surfaces, P5).
4. **Destinations and shortcuts (D70, proposed).** Activity, Devices and Settings are added in [navigation §Destinations](../../specs/ui/navigation.md#destinations) order (Home, Games, Activity, Devices, Settings). Each is shown only by the task that builds its screen end to end (F2); no placeholder. `Destination` grows to five; Ctrl/Cmd+1–5 select them and Ctrl/Cmd+, opens Settings ([app-shell §Desktop window](../../specs/ui/app-shell.md#desktop-window)). The tray's "Open LemuSync" opens `lemusync://settings`.
5. **Storage migration (proposed).** Settings → Storage **views and tests** the current backend and edits non-destructive fields in 3d; **changing provider (guided repo migration)** is specced but its flow is deferred to its own plan (it is a copy-verify-switch engine operation, not UI-only). 3d's Storage page says so where the action would be. This keeps 3d shippable without new migration engine code (P1, F2).

## Global constraints

- Everything in 3b/3c Global constraints still holds (tokens only, no `Platform.isX` visuals, `LsSize.target`, semantics, reduce motion, 200 % text, goldens on Linux only with `pump()`, every new or changed PNG opened, fake link in every Dart test, the Rust side tested against a real `lemusync_ipc::Server` in a temp dir and a real `Store::fs` in a temp dir, never the maintainer's socket or repo, W5 trailer only, toolchain PATH).
- **Errors are values.** Every new call returns a result type with the daemon's `code` (config-and-cli §Error codes) and a localized text chosen by code; the raw `message` is secondary. Nothing throws to a widget.
- **Writes ask first.** Any setting change that affects sync (lease ttl, conflict policy, storage) and any destructive action goes through `ConfirmDialog`, Cancel focused. A theme/language change is not destructive and applies live without a dialog.
- **Reliability untouched.** The activity log is best-effort and off the save path; it must not add a failure mode to sync (B3, I1–I6). The Devices last-seen write is best-effort the same way.
- **Paths:** Dart receives a path only where the user must see it (grant folders, the local-folder backend path, PathField in Emulators/Advanced). Grants are added only by explicit user action (B2).
- **P6:** every string in `app_en.arb` (with `@description`) and `app_es.arb`; each task lists its keys in its As built note. Neutral Latin American Spanish, "tú". CLI lines stay untranslated code; on Android pass `cli: null` when `needsApply` (there is no Android build in 3d, but keep the pattern for parity).
- **Goldens may pump past a fixed-length theme animation.** The theme change animation stays for users; the one golden that shows a config-driven theme (`ui_config_golden_test.dart`) pumps past it in two 400 ms steps (the theme lerp, then the per-widget style animations it starts, such as a button label; one step leaves the label in the old theme), an explicit exception to "goldens use `pump()` only".
- **Live `ui.*`.** A Settings page that writes `ui.*` calls `AppController.refreshUiConfig()` after a successful `configSet` so the change applies live.
- **No polling.** Lists (devices, activity) are fetched when their screen opens, after an action, and when `last_sync_ms` changes, as Games is.
- Each task ends with `just check` green (plus `cd app && flutter test`), then its commit, with this plan's boxes ticked and its board row updated in the same commit.

## Order and parallel groups

Task 1 is the gate: it writes the specs and decisions every other task reads, and it is reviewed before any build. After it, tasks run in waves; tasks in the same wave touch disjoint files and run in parallel (one builder each, then a ruthless reviewer, then a fixer only if the review finds blocking issues):

- **Wave A**: Task 6 (Settings config backend, `local_config.rs`) and Task 15 (Flatpak + packaging, `packaging/`) are disjoint from everything and run in parallel. **Tasks 2 and 4 run in sequence (2 → 4)**: Task 2 wires `refresh_device` into the daemon post-sync step and Task 4 subscribes the daemon to the Event bus — **both edit `crates/daemon/src/run.rs`**, so Task 4's worktree is branched after Task 2 merges (the guard stays in the daemon by layering, B1; this is a genuine sequence, not a mergeable overlap). Task 2 (Devices engine) then Task 4 (Activity daemon log). Tasks 2, 6, 15 start together; 4 follows 2.
- **Wave B**: Task 8 (destinations enum, shortcuts, theme/locale from config, needs 6) runs parallel to the protocol/CLI pair. **Tasks 3 and 5 run in sequence (3 → 5), not in parallel**: both edit `crates/api/src/wire.rs`, `crates/api/src/lib.rs` and `crates/engine/src/remote.rs`, so parallel builders would collide. Task 3 (Devices protocol+CLI, needs 2) then Task 5 (Activity protocol+CLI, needs 4).
- **Wave C**: Task 7 (bridge devices+activity+config calls, FRB, Dart link + fake; needs 3, 5, 6), Task 9 (Settings shell + per-section route table + per-section controllers + page stubs; needs 6, 8).
- **Wave D** (parallel, disjoint files by construction): Task 10 (Settings → Storage), Task 11 (Settings → Emulators + Advanced), Task 12 (Settings → Notifications) — each fills **only its own page + controller file** that Task 9 stubbed, touching no shared file (needs 9); Task 13 (Activity screen; needs 7, 8), Task 14 (Devices screen; needs 7, 8). The only shared edit in Wave D is each screen task appending its one-line entry to the `builtDestinations` list (Task 8); these are trivial appends the orchestrator merges when collecting worktrees.
- **Wave E**: Task 16 (performance + accessibility + goldens + M3 gate; needs 9–14). Task 16 Step "M3 timing" is the maintainer's.

Parallel tasks run in isolated git worktrees (one per builder); the orchestrator merges each onto `feat/3d-polish` and keeps `just check` green at each merge. Any two tasks the waves above place in parallel touch disjoint files except the one-line `builtDestinations` appends noted for Wave D.

## File map

| Path | Responsibility | Task |
|---|---|---|
| `docs/specs/ui/navigation.md`, `app-shell.md`, `config-and-cli.md`, `platforms/desktop.md`, new `docs/specs/ui/activity.md` + `devices.md` (or sections), `docs/decisions.md` (D67–D70) | Specs + decisions for the new surfaces | 1, each task's As built |
| `crates/engine/src/repo.rs` (`DeviceRecord` format 2, `list_devices`), `crates/engine/src/devices.rs` (`Engine::devices`) | Devices read-path | 2 |
| `crates/engine/src/activity.rs`, `crates/daemon/src/` (write hooks) | Activity log + `Engine::activity` | 4 |
| `crates/engine/src/local_config.rs` | Recognise + validate `ui.*`, `notifications.*` | 6 |
| `crates/api/src/wire.rs`, `crates/api/src/lib.rs` (`DevicesReport`, `ActivityReport`), `crates/engine/src/remote.rs` | `Request::Devices`, `Request::Activity`; dispatch | 3, 5 |
| `crates/cli/src/devices_cmd.rs`, `crates/cli/src/activity_cmd.rs` | `lemusync devices`, `lemusync activity` | 3, 5 |
| `crates/bridge/src/link/{devices,activity,config}.rs`, `model.rs` (DTOs), `crates/bridge/src/api/daemon.rs`, `app/lib/app/daemon_link.dart`, `app/test/support/fake_link.dart` | Bridge calls + FRB + Dart link + fake | 7 |
| `app/lib/app/destination.dart`, `app_shell.dart`, `shortcuts.dart`, `app_controller.dart`, `app/lib/design/ls_theme.dart` | Five destinations, shortcuts, theme/locale from config | 8 |
| `app/lib/screens/settings/**` | Settings shell + sub-pages | 9–12 |
| `app/lib/screens/activity/activity_screen.dart`, `app/lib/design/components/activity_list.dart` | Activity destination | 13 |
| `app/lib/screens/devices/devices_screen.dart` | Devices destination | 14 |
| `packaging/flatpak/**`, `packaging/store/{en,es}/`, `.github/workflows/release.yml` | Flatpak manifest, AppStream metainfo, release note | 15 |
| `app/test/**` (goldens, perf, a11y) | Visual + budget + semantics tests | 13, 14, 16 |

---

### Task 1: specs, decisions, config keys (gate)

**Files:** this plan; `docs/progress/README.md` (board row); `docs/decisions.md` (D67 activity source, D68 device last-seen, D69 config keys, D70 destinations+shortcuts, each as the proposals above); `docs/specs/config-and-cli.md` §Config file (new `ui.*`, `notifications.*` keys, defaults, validation ranges) and §Commands (`devices`, `activity`); `docs/specs/ui/navigation.md` §Destinations (note the five are built in 3d) and §Flows (Storage change says provider migration is deferred); `docs/specs/ui/app-shell.md` (Destinations/shortcuts/tray plan for 3d); `docs/specs/platforms/desktop.md` (Flatpak as built target, V-DESK-2 pointer; belongs to Task 15, not Task 1); new spec sections for Activity and Devices (either sections under existing UI specs or `docs/specs/ui/activity.md` + `devices.md` with the standard header, added to `docs/index.md`).

- [x] **Step 1:** Write the four decisions D67–D70 (full text, rationale, rejected alternatives), each dated and ID'd.
- [x] **Step 2:** Add the config-and-cli §Config file rows for `ui.theme`, `ui.language`, `notifications.enabled`, `notifications.<class>`, with defaults and valid values; add `lemusync activity [--json] [--since …] [--kind …]` to §Commands beside the existing `lemusync devices` row.
- [x] **Step 3:** Write the Activity and Devices spec (purpose, the read model, the fields each entry/record carries, filters, edge cases, Verify). Status: Draft. Fill **Code:** `—` for now. Add any new spec file to `docs/index.md` (row + reading path) so `cargo xtask docs-check` passes.
- [x] **Step 4:** Note in navigation §Destinations and app-shell §Destinations as built that 3d builds Activity, Devices, Settings in order; Ctrl/Cmd+1–5 and Ctrl/Cmd+,; tray "Open LemuSync" → `lemusync://settings`.
- [x] **Step 5:** `cargo xtask docs-check` green. Commit; tick this task; update the board row.

### Task 2: Devices engine read-path

**Files:** Create `crates/engine/src/devices.rs`; Modify `crates/engine/src/repo.rs` (`DeviceRecord` → `format: 2` with `last_seen_ms: Option<u64>` + `#[serde(default)]`; add `list_devices()` over `DEVICE_DIR` reusing `list`/decrypt; keep reading `format: 1`; add `refresh_device(&self, d)` using `PutMode::Overwrite` with AAD `device\0<id>`, modelled on `put_lease` (repo.rs:445–453) — **`put_device` stays `CreateOnly`/idempotent and must not be reused for the refresh**), `crates/engine/src/setup.rs` (write `format: 2`, `last_seen_ms: Some(now)` on init/join), the daemon sync path (best-effort `refresh_device` at most once/minute); Test: `crates/engine/src/devices.rs` tests + a `repo.rs` round-trip test for format 1 and 2 and an overwrite test (second `refresh_device` changes `last_seen_ms`).

**Interfaces:**
- Produces: `Engine::devices(&self) -> Result<DevicesReport, EngineError>`; `DevicesReport { api_version: u32, devices: Vec<DeviceInfo> }` (carry `api_version` like every existing report); `DeviceInfo { id: String, name: String, last_seen_ms: Option<u64>, this_device: bool, sessions: Vec<DeviceSession> }`; `DeviceSession { stream: String, player: String, game: String, since_ms: u64 }` derived from the live leases behind `Request::LeaseStatus` (`Vec<LeaseInfo>`: `device_id`/`player`/`emulator`/`game`/`renewed_at_ms`/`live`); `since_ms` is approximate (`renewed_at_ms`, not session start — note this). Exact wire struct lands in `crates/api/src/lib.rs` in Task 3; here define the engine-internal shape and a conversion.

- [x] **Step 1:** Failing test: a repo with two device records (one this device) lists both; a `format: 1` record yields `last_seen_ms: None` via `#[serde(default)]`; `refresh_device` on an existing id overwrites `last_seen_ms` (proving the new Overwrite path, not the no-op `put_device`).
- [x] **Step 2:** Run it; confirm it fails (no `list_devices`/`devices`/`refresh_device`).
- [x] **Step 3:** Implement the `format: 2` field, newer-tolerance on read (a record from a future build degrades gracefully, not a hard error, for B1), `list_devices`, `refresh_device` (Overwrite), `Engine::devices`; wire `refresh_device` into the daemon's post-sync step behind an **in-memory** timestamp guard (resets to one write per process start — acceptable, state this). `lemusync-security`: reads decrypt with the repo key, AAD unchanged; a record that does not decrypt or parse is skipped (as leases are).
- [x] **Step 4:** Run tests; green. Add the crash/skip test (a device object that vanishes between list and read is skipped).
- [x] **Step 5:** `just check` green. Commit; tick; update board.

### Task 3: Devices protocol + CLI

**Files:** Modify `crates/api/src/wire.rs` (`Request::Devices`, `Response::Devices(DevicesReport)`), `crates/api/src/lib.rs` (`DevicesReport` with `api_version`, `DeviceInfo`, `DeviceSession`, serde, a `--json` doc example), `crates/engine/src/remote.rs` (dispatch `Devices` → `Engine::devices`); Create `crates/cli/src/devices_cmd.rs` (`lemusync devices [--json]`, localized human output, through the daemon then in-process per config-and-cli §Through the daemon); Test: wire round-trip in `wire.rs`, a CLI test against a temp repo. **Runs after Task 2 and before Task 5 (shares `wire.rs`/`lib.rs`/`remote.rs` with Task 5 — never parallel with it).**

**Interfaces:**
- Consumes: `Engine::devices` (Task 2).
- Produces: the `DevicesReport` wire shape the bridge reads in Task 7; stable English `--json` keys.

- [x] **Step 1:** Failing wire test: the enum is `#[serde(tag = "cmd", rename_all = "snake_case")]`, so `Request::Devices` serializes to `{"cmd":"devices"}` (not `request`); `Response::Devices` round-trips as `{"ok":"devices","data":…}`.
- [x] **Step 2:** Run; fails.
- [x] **Step 3:** Add the variants, dispatch, and the CLI command (human + `--json`). Register it in the CLI parser and help.
- [x] **Step 4:** Tests green; `lemusync devices --json` on a temp repo lists this device.
- [x] **Step 5:** `just check`; commit; tick; board. As built: fill **Code:** in the Devices spec.

### Task 4: Activity log engine

**Files:** Create `crates/daemon/src/activity.rs` (`ActivityLog`: append-only JSONL under `<data>/`, versioned entries, 5 MiB rotation × 3; `append(entry)` best-effort; `read(limit, filter)`); Modify `crates/daemon/src/run.rs` so the daemon **subscribes to its existing Event bus** (`ConflictDetected`, `SessionChanged`, `StatusChanged`, `TransferProgress`: `crates/api/src/wire.rs`) and appends from the event stream — **entirely outside the engine save path** (B1/B3; the engine gains no file-log I/O); Modify `crates/engine/src/remote.rs` to answer `Engine::activity` by reading the daemon-owned log path, or expose the read through the daemon's request dispatch (keep the reader where the writer is). Test: `activity.rs` (append+read+rotate+filter; a write to a read-only dir is dropped without error), plus a daemon test that an event produces an entry.

**Interfaces:**
- Produces: `ActivityEntry { format: u32, ts_ms: u64, kind: ActivityKind, game: Option<String>, emulator: Option<String>, player: Option<String>, device: Option<String>, detail: Option<String>, code: Option<String> }`; `ActivityKind` = `sync | conflict | restore | resolve | error`; a reader `activity(limit, filter) -> Result<ActivityReport, _>` whose `ActivityReport` carries `api_version`. The reader lives with the daemon-owned log; Task 5 dispatches the request to it.

- [x] **Step 1:** Failing test: appending N entries then reading with `limit` returns the newest N in order; filtering by kind narrows; rotation keeps ≤ 3 old files; an append that fails to write returns `Ok(())` and drops the entry (B3, V-3D-1 true by construction since the writer is the daemon event subscriber, not the engine).
- [x] **Step 2:** Run; fails.
- [x] **Step 3:** Implement the log + the daemon event subscription + the reader. `lemusync-security`: entries are redacted (no secrets, no full save paths) — reuse `redact` where text is user-derived.
- [x] **Step 4:** Tests green; the reliability suite stays green (no new sync failure mode).
- [x] **Step 5:** `just check`; commit; tick; board.

### Task 5: Activity protocol + CLI

**Files:** Modify `crates/api/src/wire.rs` (`Request::Activity { limit, since_ms, kind }`, `Response::Activity(ActivityReport)`), `crates/api/src/lib.rs` (`ActivityReport` with `api_version`, `ActivityEntry` wire shape, serde + `--json` example), `crates/engine/src/remote.rs` (dispatch to the daemon-owned reader from Task 4); Create `crates/cli/src/activity_cmd.rs` (`lemusync activity [--json] [--since <dur>] [--kind <k>]`); Test: wire round-trip, CLI test. **Runs after Task 3 (shares `wire.rs`/`lib.rs`/`remote.rs` with it — never parallel with Task 3).**

**Interfaces:**
- Consumes: the Task 4 reader.
- Produces: the `ActivityReport` wire shape for Task 7.

- [x] **Step 1:** Failing wire test: `Request::Activity` serializes with the `cmd` tag to `{"cmd":"activity", …}` (not `request`); `Response::Activity` round-trips as `{"ok":"activity","data":…}`.
- [x] **Step 2:** Run; fails.
- [x] **Step 3:** Add variants, dispatch, CLI command (human + `--json`, localized), parser + help.
- [x] **Step 4:** Tests green; `lemusync activity --json` returns entries after a sync in a temp repo.
- [x] **Step 5:** `just check`; commit; tick; board. Fill **Code:** in the Activity spec.

### Task 6: Settings config backend (new keys + bridge pass-through readiness)

**Files:** Modify `crates/engine/src/local_config.rs` (recognise + validate `ui.theme`, `ui.language`, `notifications.enabled`, `notifications.<class>`; defaults; invalid value → config error code; hot-reload like the rest); Test: `local_config.rs` (each key accepts valid values, rejects invalid, round-trips through `config set`/`get`, survives save with comments).

**Interfaces:**
- Produces: the config keys the bridge `config` call and the Settings UI read/write via the existing `Request::Config(ConfigOp)`.

- [x] **Step 1:** Failing tests: `config set ui.theme dark` persists; `config set ui.theme nope` is a config error; `config get ui.language` default is `system`; `notifications.enabled` round-trips.
- [x] **Step 2:** Run; fail.
- [x] **Step 3:** Implement recognition + validation; keep `toml_edit` merge (comments/order survive). `lemusync-backend`/`lemusync-security`: no new file surface, values are plain enums/bools, nothing executable.
- [x] **Step 4:** Tests green.
- [x] **Step 5:** `just check`; commit; tick; board. Update config-and-cli **Code:**.

### Task 7: bridge devices + activity + config calls, FRB, Dart link

**Files:** Create `crates/bridge/src/link/{devices,activity,config}.rs` (one function per request, short connection + timeout, share `connect`/`exchange` from `calls.rs`); Modify `crates/bridge/src/link/model.rs` (`DeviceDto`, `DeviceSessionDto`, `ActivityEntryDto`, `ConfigValueDto`), `crates/bridge/src/api/daemon.rs` (FRB surface), `app/lib/app/daemon_link.dart` (`DaemonLink.devices()`, `.activity(...)`, `.configGet/List/Set/Unset(...)` returning `CallResult`), `app/test/support/fake_link.dart` (script them); Test: Rust link tests against a real `lemusync_ipc::Server`; Dart `fake_link` round-trips.

**Interfaces:**
- Consumes: Tasks 3, 5, 6 wire shapes.
- Produces: `DaemonLink` methods + DTOs the UI tasks consume. Names: `DeviceDto { id, name, lastSeenMs, thisDevice, sessions }`, `ActivityEntryDto { tsMs, kind, game, emulator, player, device, detail, code }`, `ConfigValueDto`.

- [x] **Step 1:** Failing Rust test: `devices()` over a temp `Server` returns this device; `activity()` returns entries; `config_set/get` round-trips.
- [x] **Step 2:** Run; fail.
- [x] **Step 3:** Implement the link functions, DTOs, FRB surface; regenerate FRB; add `DaemonLink` methods and fake. Errors are `CallResult` with code + localized text (app-shell §Connection). `lemusync-security`: no secret crosses here (config values for `ui.*`/`notifications.*` are not secrets); the S3 secret for Storage still follows 3c's Dart→Rust-once rule in Task 10.
- [x] **Step 4:** `cargo test` + `flutter test` green.
- [x] **Step 5:** `just check`; commit; tick; board.

### Task 8: five destinations, shortcuts, theme + locale from config

**Files:** Modify `app/lib/app/destination.dart` (add `activity`, `devices`, `settings` in navigation order), `app/lib/app/app_shell.dart` (render all built destinations in order), `app/lib/app/shortcuts.dart` (Ctrl/Cmd+1–5, Ctrl/Cmd+,), `app/lib/app/app_controller.dart` (read `ui.theme`/`ui.language` via `configGet`, expose `themeMode`/`locale`, refresh on change), `app/lib/design/ls_theme.dart` (map `ui.theme` value → light/dark/hc variants), the app root (apply `themeMode` + `locale`); the Linux tray/deep-link note for `lemusync://settings`; Test: controller test (config value → themeMode/locale), shortcut test, a golden per new theme variant on an existing screen.

**Interfaces:**
- Consumes: Task 6 keys, Task 7 `configGet`.
- Produces: `Destination` with five values in navigation order; `AppController.themeMode`, `.locale`; and an **explicit `const List<Destination> builtDestinations` in `app_shell.dart`, initialised to `[Destination.home, Destination.games]` only**. `AppShell` renders the bar/rail/sidebar from `builtDestinations`, never from the full enum, so adding the three new enum values here shows nothing new (F2 guaranteed by construction, not by reviewer vigilance). Each screen task (9 → settings, 13 → activity, 14 → devices) appends its value to `builtDestinations` as the final step that lands its screen; these are one-line appends the orchestrator merges across worktrees. Shortcuts Ctrl/Cmd+3/4/5 and Ctrl/Cmd+, resolve to a destination only when it is in `builtDestinations` (a shortcut to an unbuilt destination is a no-op).

- [x] **Step 0 (F2 gate):** A test that `AppShell` with the default `builtDestinations` shows exactly Home and Games — no empty Settings/Activity/Devices tab exists at this task's commit.

- [x] **Step 1:** Failing tests: `ui.theme=dark` → `ThemeMode`/token set is dark; `ui.language=es` → `Locale('es')`; `system` follows the platform; Ctrl/Cmd+, targets Settings.
- [x] **Step 2:** Run; fail.
- [x] **Step 3:** Implement enum, shortcuts, theme/locale plumbing, live refresh on config change. Keep `deep_link.dart` pure; add `lemusync://settings` → Settings.
- [x] **Step 4:** Tests green; new goldens opened and checked.
- [x] **Step 5:** `just check` + `flutter test`; commit; tick; board. As built: app-shell §Destinations, §Desktop window.

### Task 9: Settings shell + Players + Language + About

**Files:** Create `app/lib/screens/settings/settings_screen.dart` (the Settings destination: a list of the seven sections Players · Storage · Emulators · Notifications · Language · Advanced · About, adaptive master-detail like Games, driven by a **route table**), `settings/settings_section.dart` (the `SettingsSection` enum + a route table mapping each section to its page builder), `settings/players_page.dart` + `players_controller.dart`, `settings/language_page.dart` + `language_controller.dart`, `settings/about_page.dart`; **plus empty page+controller stub files for the sub-pages Tasks 10–12 own** — `settings/storage_page.dart`+`storage_controller.dart`, `settings/emulators_page.dart`+`emulators_controller.dart`, `settings/advanced_page.dart`+`advanced_controller.dart`, `settings/notifications_page.dart`+`notifications_controller.dart` — each a minimal `EmptyState`/placeholder wired into the route table so Tasks 10–12 **only fill their own files and never edit the shell or the route table** (makes Wave D disjoint); append `Destination.settings` to `builtDestinations`; Test: controller + each built page against `fake_link`; goldens at the three size classes for the Settings index.

**Interfaces:**
- Consumes: Tasks 7, 8. Players reuses `playersList`/`playersAdd` (3c). Language writes `ui.language` via `configSet` and the app applies it live (Task 8): after a successful `configSet` it calls `AppController.refreshUiConfig()` (Global constraints, Live `ui.*`). About reads version/repo from `status`.
- Produces: `SettingsSection` enum + the route table (section → page builder) that Tasks 10–12 fill **in their own files**; per-section controllers each in their own file. **No shared controller: there is no monolithic `settings_controller.dart` that sub-pages edit** (resolves the Wave D collision).

- [x] **Step 1:** Failing tests: Settings index lists the seven sections in order (the three stub sections render an `EmptyState`, not a broken tab); Players lists players and adds one; Language switch writes `ui.language` and flips the app locale; About shows the daemon version.
- [x] **Step 2:** Run; fail.
- [x] **Step 3:** Build the shell, the route table, the stub files, and the three real pages (Players, Language, About). Strings in en + es. `lemusync-ui`: tokens only, semantics, 200 % text, focus order.
- [x] **Step 4:** Tests + goldens green.
- [x] **Step 5:** `just check` + `flutter test`; commit; tick; board. As built: navigation §Destinations. **Note for Tasks 10–12:** the three stub sections are visibly placeholder until their task lands; because Settings as a whole works end to end (four real sections) the destination is not half-wired (F2), but the stub sections must read as "coming in this phase", and the plan's own Wave D completes them before M3 (Task 16).

### Task 10: Settings → Storage

**Files:** Fill the stubs `app/lib/screens/settings/storage_page.dart`+`storage_controller.dart` (edit only these two files Task 9 stubbed — not the shell or route table); Test: against `fake_link` (view current backend, test/probe, a failed probe shows the coded text; "Change provider" is disabled/explained per decision 5); golden.

**Interfaces:** Consumes Task 9 shell; `BackendCard`; `backend_show`/`backend_test` (3c/engine). Secrets (S3) follow 3c's Dart→Rust-once rule; `SecretField`, cleared after the call.

- [x] **Step 1:** Failing tests: Storage shows the current provider and health; Test runs a probe and shows success/coded failure; editing a non-secret field saves; "Change provider" shows the deferred-migration note. (As built: no edit test, `backend.*` is not settable, so fields are read only with the CLI line; probe is `Request::Doctor` through the new `doctor` bridge call.)
- [x] **Step 2–5:** as the pattern (fail → build → green → `just check` → commit → tick → board). `lemusync-security` on the secret path.

### Task 11: Settings → Emulators + Advanced

**Files:** Fill the stubs `app/lib/screens/settings/emulators_page.dart`+`emulators_controller.dart` (list emulators from `scan`/`grant_list`/`profiles`; per-emulator path override + extra roots via `PathField`; validate shows resolved paths + grants; **the "Add emulator or custom path" power flow of [navigation §Flows](../../specs/ui/navigation.md#add-emulator-or-custom-path-power)** — add a folder/custom profile via the picker (`FolderPicker`), `grant_add` on explicit confirmation (B2), then `scan`/validate shows the resolved paths and grants) and `settings/advanced_page.dart`+`advanced_controller.dart` (power view of `config list`/`get`/`set`/`unset`; theme override selector writing `ui.theme` (then `AppController.refreshUiConfig()`, Global constraints, Live `ui.*`); lease ttl and conflict policy with `ConfirmDialog` since they affect sync); **edit only these four files that Task 9 stubbed — not the Settings shell or route table** (Wave D disjointness); Test: `fake_link` (override validates and saves; an invalid path shows the coded error; Add-emulator grants a chosen folder only after explicit confirm and re-scans; theme selector writes `ui.theme` and applies live; ttl out of range is rejected); goldens.

**Interfaces:** Consumes Tasks 7, 9 (its stubbed page+controller files + the `FolderPicker`/`grant_add` surface from 3c). `lemusync-emulator-profile` for path/override semantics; `lemusync-security` for paths from the user (grants only on explicit action, B2). Reuses `config` calls (Task 7).

- [x] **Steps 1–5:** the pattern. Advanced's ttl/conflict changes go through `ConfirmDialog` (Cancel focused). Covers the Add-emulator flow 3c deferred to 3d.

### Task 12: Settings → Notifications

**Files:** Fill the stubs `app/lib/screens/settings/notifications_page.dart`+`notifications_controller.dart` (toggles for `notifications.enabled` and each status class, writing config; disabled rows explain when the daemon/tray drives them; edit only these two files Task 9 stubbed); Test: `fake_link` (each toggle writes its key; the master off disables the rest); golden.

**Interfaces:** Consumes Tasks 6, 7, 9; [status-and-notifications](../../specs/ui/status-and-notifications.md) for the class list.

- [x] **Steps 1–5:** the pattern.

### Task 13: Activity screen

**Files:** Create `app/lib/screens/activity/activity_screen.dart` (timeline, newest first, lazy; filter chips for sync/conflict/restore/error), `app/lib/design/components/activity_list.dart` (+ gallery entry); Modify the Activity destination to become visible; Test: controller + list against `fake_link` (entries render per kind; filters narrow; empty state; error state); goldens at three size classes + the error/empty states.

**Interfaces:** Consumes Tasks 7, 8. Fetched on open, after an action, and on `last_sync_ms` change (no polling). Each entry's localized text is chosen by `kind`/`code`.

- [x] **Steps 1–5:** the pattern. Strings en + es. `lemusync-ui`.

### Task 14: Devices screen

**Files:** Create `app/lib/screens/devices/devices_screen.dart` (list of repo devices with `DeviceChip`, name, last seen (relative, "unknown" for format-1), active sessions; this device marked, with a link to its settings); Modify the Devices destination to become visible; Test: controller against `fake_link` (devices render; this device marked; a session shows its game/player; empty/error states); goldens at three size classes.

**Interfaces:** Consumes Tasks 7, 8. `DeviceDto`; relative-time via `format.dart`.

- [x] **Steps 1–5:** the pattern. Strings en + es. `lemusync-ui`. Built: `DevicesScreen` + `DevicesController`, new `DeviceChip`, `Destination.devices` in `builtDestinations` (home, games, devices), goldens at three size classes plus es, empty and error.

### Task 15: Flatpak (SP11) + packaging

**Files:** Create `packaging/flatpak/<app-id>.yml` (manifest: the app + bundled daemon, document/FileChooser portals per [D41](../../decisions.md#d41-a-flatpak-lemusync-reaches-emulator-folders-through-the-document-portal-2026-11-01), no per-emulator `--filesystem`), `packaging/flatpak/<app-id>.metainfo.xml` (AppStream), `.desktop` file, `packaging/store/{en,es}/` listings ([i18n](../../specs/i18n.md)); Modify `.github/workflows/release.yml` + [release §Artifacts](../../specs/release.md#artifacts) note; Test: build the Flatpak here (`flatpak-builder`), `appstreamcli validate` the metainfo, and smoke-test the three V-DESK-2 claims that this machine can prove.

- [x] **Step 1:** Write the manifest, metainfo, `.desktop`; `appstreamcli validate` passes.
- [ ] **Step 2 (not done: `flatpak-builder` is not installed on this host, and a build needs the Freedesktop SDK download):** `flatpak-builder` builds the bundle on this CachyOS host; the app launches sandboxed.
- [ ] **Step 3 (not done: needs Step 2):** SP11 smoke test (what this host proves): the FileChooser portal grants a folder under another app's `~/.var/app/<id>` (e.g. a Cemu/Dolphin folder); the grant survives an app restart; a background `lemusyncd` in the sandbox watches a granted folder through `/run/user/<uid>/doc/`. Record results under [desktop V-DESK-2](../../specs/platforms/desktop.md#verify); move any proven fact into the body with its evidence (W3), leave session-restart/other-machine items as Verify.
- [x] **Step 4:** release.yml packaging note (Flatpak is a "later" artifact; keep `.deb`/`.rpm`/`.AppImage`/`.tar.gz` as now).
- [ ] **Step 5:** `just check`; commit; tick; board. `lemusync-security` reviews the sandbox permission set (minimal, portal-first, B2) and the supply chain ([security §Supply chain](../../specs/security.md#supply-chain)).

### Task 16: performance + accessibility pass + goldens + M3 gate

**Files:** `app/test/**` golden + perf + a11y tests across the new screens; Modify any screen the pass finds under budget; Test (golden scope kept to the 3c norm, P1, so every PNG stays hand-reviewable): the **full theme matrix {light, dark, hc-light, hc-dark} on one representative screen** (Settings index) plus a **light / en + es** golden for each other new screen and its empty/error states, size classes {compact, medium, expanded} where layout changes — a handful per screen, not a 24-cell matrix; frame-budget perf tests (≤ 8 ms UI+raster, no frame over budget on navigation/scroll/status animation, [design-system §Performance](../../specs/ui/design-system.md#performance)); a11y: semantics labels, focus order, 200 % text, reduce motion, WCAG AA contrast checked in all four themes (via the representative screen plus contrast assertions, not a full golden per theme per screen).

- [ ] **Step 1:** Add the goldens at the scope above; open and check every new/changed PNG by hand (feasible because the set is bounded, as 3c kept it).
- [ ] **Step 2:** Add perf tests; fix any screen over budget (list virtualization, const widgets, cached builders).
- [ ] **Step 3:** a11y sweep; fix gaps.
- [ ] **Step 4:** `just check` + `flutter test` green.
- [ ] **Step 5 (maintainer):** M3 timing — a new user, install → first synced save, unaided, under 3 minutes; goldens pass for every size class, theme and locale; frame budgets met. Record the result; this is the gate. Commit; tick; board.

## Verify

- **V-3D-1** The activity log never adds a sync failure mode (B3). Proven by the Task 4 test that a failed append returns `Ok` and by the reliability suite staying green.
- **V-3D-2** Flatpak portal folder access across `~/.var/app/<id>`, grant persistence across app and session restart, background-daemon watch through `/run/user/<uid>/doc/` — SP11, Task 15; see [desktop V-DESK-2 and V-DESK-7](../../specs/platforms/desktop.md#verify) (V-DESK-7: daemon autostart, `flatpak run` launches and `/proc` from inside the sandbox). Session-restart and other-machine items may remain Verify if this host can't prove them.
- **V-3D-3** M3 timing (under 3 minutes) — Task 16 Step 5, the maintainer's run.

## Self-review

- Spec coverage: Settings (9–12), Add-emulator power flow (11), Activity (4,5,7,13), Devices (2,3,7,14), theme override (6,8,11), performance + a11y (16), Flatpak + packaging (15) — every roadmap item and cited flow for 3d has a task.
- No placeholder destination renders at a merge to main (F2) — `AppShell` renders only `builtDestinations` (Task 8 Step 0), which reaches all five only after Wave D; the 3d branch merges to main only at the Task 16 gate, with no stub sections left.
- Type consistency: `DevicesReport`/`DeviceInfo`/`DeviceSession` (2) → wire (3) → `DeviceDto`/`DeviceSessionDto` (7) → UI (14); `ActivityEntry`/`ActivityKind` (4) → wire (5) → `ActivityEntryDto` (7) → UI (13); `ui.theme`/`ui.language`/`notifications.*` (6) → config calls (7) → Task 8/11/12.
