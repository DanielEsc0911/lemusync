# Phase 3d, Settings · Activity · Devices · polish · packaging

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking. Also follow the project skills: `lemusync-feature` (always), `lemusync-docs` (every task), `lemusync-ui` (Tasks 8–14, 16), `lemusync-backend` (Tasks 2, 6, 10), `lemusync-security` (Tasks 2, 3, 4, 5, 6, 7, 15: store/crypto reads, new config fields, IPC, Flatpak sandbox), `lemusync-emulator-profile` (Task 11).

**Goal:** The last three destinations — **Activity**, **Devices**, **Settings** — plus the **theme override**, the **performance and accessibility pass**, and **Flatpak (SP11) + packaging**, all shipped end to end (F2, no half-wired feature). After 3d the desktop app shows all five destinations of [navigation §Destinations](../../specs/ui/navigation.md#destinations) in order, every flow has its goldens, and the frame budgets are met. This is the last Phase 3 plan and the gate to **M3** ([roadmap](../roadmap.md#phase-3-flutter-app-desktop)): a new user goes from install to first synced save in under 3 minutes unaided. Linux first, no per-OS visual branch.

**Architecture:** Same shape as 3b/3c ([app-shell](../../specs/ui/app-shell.md)): Flutter → FRB → `crates/bridge/src/link/` → `lemusync_ipc::Client` → `lemusyncd`. Unlike 3c, **3d does add engine, protocol and CLI code**: Activity and Devices have no query path today, and the theme/language/notification settings add local config keys. The additions are small and format-versioned (B1): Devices reuses the existing `DeviceRecord` (`crates/engine/src/repo.rs`, written on init/join) and adds one heartbeat field; Activity is a new **local, append-only, best-effort** log that never blocks or fails a sync (B3); Settings reuses the existing `Request::Config(ConfigOp)` path (`crates/api/src/wire.rs`) and adds recognised keys. Every new request is one `Request`/`Response` pair dispatched in `crates/engine/src/remote.rs`, one CLI command, and one bridge call (one short connection each, with a timeout, as `link/calls.rs`). In Dart, the new destinations are bodies on the 3b `AppShell`, each with its own small controller tested against `FakeDaemonLink`.

**Tech Stack:** as 3c (Rust 1.99.0, FRB 2.13.0, Flutter 3.47.6). No new Dart packages. New tooling only in Task 15: `flatpak`/`flatpak-builder` and `appstreamcli` (build host only, not a runtime dependency).

**Spec:** [navigation](../../specs/ui/navigation.md) §Destinations, §Flows (Storage change, Add emulator); [app-shell](../../specs/ui/app-shell.md) §Destinations as built; [design-system](../../specs/ui/design-system.md) §Components, §Accessibility, §Performance; [config-and-cli](../../specs/config-and-cli.md) §Config file, §Commands (`devices`, `config`), §Error codes; [sync-model](../../specs/sync-model.md) §Repo layout (device records), §Leases; [security](../../specs/security.md) §Local IPC, §Cryptography, §File-system confinement; [platforms/desktop](../../specs/platforms/desktop.md) §Packaging, V-DESK-2; [release](../../specs/release.md) §Artifacts; [status-and-notifications](../../specs/ui/status-and-notifications.md); [i18n](../../specs/i18n.md) §Terminology. Read only the sections a task names.

## Decisions for the maintainer (Task 1 records the answers)

Proposed defaults, applied unless the maintainer says otherwise (each becomes a `decisions.md` entry in Task 1):

1. **Activity source (D67, proposed).** A new **local, append-only activity log** at `<data>/activity.jsonl`, versioned (`{format:1, ts_ms, kind, …}`), written by the daemon as events occur (sync done, conflict detected, restore, resolve, error), **best-effort**: a failed write is logged and dropped, never blocking or failing a sync (B3, I1–I6 untouched). It rotates like the text log (5 MiB, 3 old files). Not synced, device-local (P1). Rejected: reconstructing the timeline from every stream's manifests on each open (network cost, P1); reusing the redacted text log (unstructured, not filterable).
2. **Devices "last seen" (D68, proposed).** Bump `DeviceRecord` to `format: 2` adding `last_seen_ms`, refreshed by the daemon on a cheap cadence (on each successful sync, at most once per minute), one small encrypted object write like a lease renewal. A `format: 1` record (no `last_seen_ms`) reads fine and shows "last seen: unknown" (B1: older builds already `#[serde(deny_unknown_fields)]`, so the field bump ships with a format gate). Sessions come from live leases + the status session overlay, not the record. Rejected: a separate heartbeat object (more objects, same effect).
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
- **No polling.** Lists (devices, activity) are fetched when their screen opens, after an action, and when `last_sync_ms` changes, as Games is.
- Each task ends with `just check` green (plus `cd app && flutter test`), then its commit, with this plan's boxes ticked and its board row updated in the same commit.

## Order and parallel groups

Task 1 is the gate: it writes the specs and decisions every other task reads, and it is reviewed before any build. After it, tasks run in waves; tasks in the same wave touch disjoint files and run in parallel (one builder each, then a ruthless reviewer, then a fixer only if the review finds blocking issues):

- **Wave A** (engine/packaging, parallel): Task 2 (Devices engine), Task 4 (Activity engine), Task 6 (Settings config backend), Task 15 (Flatpak + packaging).
- **Wave B** (protocol/CLI + shell infra, parallel): Task 3 (Devices protocol+CLI, needs 2), Task 5 (Activity protocol+CLI, needs 4), Task 8 (destinations enum, shortcuts, theme/locale from config, needs 6).
- **Wave C**: Task 7 (bridge devices+activity+config calls, FRB, Dart link + fake; needs 3, 5, 6), Task 9 (Settings shell + Players + Language + About; needs 6, 8).
- **Wave D** (parallel): Task 10 (Settings → Storage; needs 9), Task 11 (Settings → Emulators + Advanced; needs 9), Task 12 (Settings → Notifications; needs 9), Task 13 (Activity screen; needs 7, 8), Task 14 (Devices screen; needs 7, 8).
- **Wave E**: Task 16 (performance + accessibility + goldens + M3 gate; needs 9–14). Task 16 Step "M3 timing" is the maintainer's.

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

**Files:** this plan; `docs/progress/README.md` (board row); `docs/decisions.md` (D67 activity source, D68 device last-seen, D69 config keys, D70 destinations+shortcuts, each as the proposals above); `docs/specs/config-and-cli.md` §Config file (new `ui.*`, `notifications.*` keys, defaults, validation ranges) and §Commands (`devices`, `activity`); `docs/specs/ui/navigation.md` §Destinations (note the five are built in 3d) and §Flows (Storage change says provider migration is deferred); `docs/specs/ui/app-shell.md` (Destinations/shortcuts/tray plan for 3d); `docs/specs/platforms/desktop.md` (Flatpak as built target, V-DESK-2 pointer); new spec sections for Activity and Devices (either sections under existing UI specs or `docs/specs/ui/activity.md` + `devices.md` with the standard header, added to `docs/index.md`).

- [ ] **Step 1:** Write the four decisions D67–D70 (full text, rationale, rejected alternatives), each dated and ID'd.
- [ ] **Step 2:** Add the config-and-cli §Config file rows for `ui.theme`, `ui.language`, `notifications.enabled`, `notifications.<class>`, with defaults and valid values; add `lemusync activity [--json] [--since …] [--kind …]` to §Commands beside the existing `lemusync devices` row.
- [ ] **Step 3:** Write the Activity and Devices spec (purpose, the read model, the fields each entry/record carries, filters, edge cases, Verify). Status: Draft. Fill **Code:** `—` for now. Add any new spec file to `docs/index.md` (row + reading path) so `cargo xtask docs-check` passes.
- [ ] **Step 4:** Note in navigation §Destinations and app-shell §Destinations as built that 3d builds Activity, Devices, Settings in order; Ctrl/Cmd+1–5 and Ctrl/Cmd+,; tray "Open LemuSync" → `lemusync://settings`.
- [ ] **Step 5:** `cargo xtask docs-check` green. Commit; tick this task; update the board row.

### Task 2: Devices engine read-path

**Files:** Create `crates/engine/src/devices.rs`; Modify `crates/engine/src/repo.rs` (`DeviceRecord` → `format: 2` with `last_seen_ms: Option<u64>`; add `list_devices()` over `DEVICE_DIR` reusing `list`/decrypt; keep reading `format: 1`), `crates/engine/src/setup.rs` (write `format: 2`, `last_seen_ms: Some(now)` on init/join), the daemon sync path (best-effort `touch_device` at most once/minute); Test: `crates/engine/src/devices.rs` tests + a `repo.rs` round-trip test for format 1 and 2.

**Interfaces:**
- Produces: `Engine::devices(&self) -> Result<DevicesReport, EngineError>`; `DevicesReport { devices: Vec<DeviceInfo> }`; `DeviceInfo { id: String, name: String, last_seen_ms: Option<u64>, this_device: bool, sessions: Vec<DeviceSession> }` where `DeviceSession` is derived from live leases (`stream`, `player`, `game`, `since_ms`). Exact struct lands in `crates/api/src/lib.rs` in Task 3; here define the engine-internal shape and a conversion.

- [ ] **Step 1:** Failing test: a repo with two device records (one this device) lists both, newest write marked `last_seen`; a `format: 1` record yields `last_seen_ms: None`.
- [ ] **Step 2:** Run it; confirm it fails (no `list_devices`/`devices`).
- [ ] **Step 3:** Implement `DeviceRecord` format gate, `list_devices`, `Engine::devices`, and `touch_device` (best-effort, rate-limited); wire `touch_device` into the daemon's post-sync step behind a timestamp guard. `lemusync-security`: reads decrypt with the repo key, AAD unchanged; a record that does not decrypt or parse is skipped (as leases are).
- [ ] **Step 4:** Run tests; green. Add the crash/skip test (a device object that vanishes between list and read is skipped).
- [ ] **Step 5:** `just check` green. Commit; tick; update board.

### Task 3: Devices protocol + CLI

**Files:** Modify `crates/api/src/wire.rs` (`Request::Devices`, `Response::Devices(DevicesReport)`), `crates/api/src/lib.rs` (`DevicesReport`, `DeviceInfo`, `DeviceSession`, serde, a `--json` doc example), `crates/engine/src/remote.rs` (dispatch `Devices` → `Engine::devices`); Create `crates/cli/src/devices_cmd.rs` (`lemusync devices [--json]`, localized human output, through the daemon then in-process per config-and-cli §Through the daemon); Test: wire round-trip in `wire.rs`, a CLI test against a temp repo.

**Interfaces:**
- Consumes: `Engine::devices` (Task 2).
- Produces: the `DevicesReport` wire shape the bridge reads in Task 7; stable English `--json` keys.

- [ ] **Step 1:** Failing wire test: `Request::Devices` serializes to `{"request":"devices"}` and `Response::Devices` round-trips.
- [ ] **Step 2:** Run; fails.
- [ ] **Step 3:** Add the variants, dispatch, and the CLI command (human + `--json`). Register it in the CLI parser and help.
- [ ] **Step 4:** Tests green; `lemusync devices --json` on a temp repo lists this device.
- [ ] **Step 5:** `just check`; commit; tick; board. As built: fill **Code:** in the Devices spec.

### Task 4: Activity log engine

**Files:** Create `crates/engine/src/activity.rs` (`ActivityLog`: append-only JSONL, versioned entries, 5 MiB rotation × 3; `append(entry)` best-effort; `read(limit, filter)`); Modify the daemon event sites (`crates/daemon/src/run.rs` and the engine sync/restore/resolve/conflict completions) to append; Test: `activity.rs` (append+read+rotate+filter; a write to a read-only dir is dropped without error).

**Interfaces:**
- Produces: `ActivityEntry { format: u32, ts_ms: u64, kind: ActivityKind, game: Option<String>, emulator: Option<String>, player: Option<String>, device: Option<String>, detail: Option<String>, code: Option<String> }`; `ActivityKind` = `sync | conflict | restore | resolve | error`; `Engine::activity(limit, filter) -> Result<ActivityReport, EngineError>`.

- [ ] **Step 1:** Failing test: appending N entries then reading with `limit` returns the newest N in order; filtering by kind narrows; rotation keeps ≤ 3 old files; an append that fails to write returns `Ok(())` and drops the entry (B3).
- [ ] **Step 2:** Run; fails.
- [ ] **Step 3:** Implement the log + `Engine::activity`; add append calls at the completion sites (never in a path that can fail the operation). `lemusync-security`: entries are redacted (no secrets, no full save paths) — reuse `redact` where text is user-derived.
- [ ] **Step 4:** Tests green.
- [ ] **Step 5:** `just check`; commit; tick; board.

### Task 5: Activity protocol + CLI

**Files:** Modify `crates/api/src/wire.rs` (`Request::Activity { limit, since_ms, kind }`, `Response::Activity(ActivityReport)`), `crates/api/src/lib.rs` (`ActivityReport`, `ActivityEntry` wire shape, serde + `--json` example), `crates/engine/src/remote.rs` (dispatch); Create `crates/cli/src/activity_cmd.rs` (`lemusync activity [--json] [--since <dur>] [--kind <k>]`); Test: wire round-trip, CLI test.

**Interfaces:**
- Consumes: `Engine::activity` (Task 4).
- Produces: the `ActivityReport` wire shape for Task 7.

- [ ] **Step 1:** Failing wire test for `Request::Activity`/`Response::Activity`.
- [ ] **Step 2:** Run; fails.
- [ ] **Step 3:** Add variants, dispatch, CLI command (human + `--json`, localized), parser + help.
- [ ] **Step 4:** Tests green; `lemusync activity --json` returns entries after a sync in a temp repo.
- [ ] **Step 5:** `just check`; commit; tick; board. Fill **Code:** in the Activity spec.

### Task 6: Settings config backend (new keys + bridge pass-through readiness)

**Files:** Modify `crates/engine/src/local_config.rs` (recognise + validate `ui.theme`, `ui.language`, `notifications.enabled`, `notifications.<class>`; defaults; invalid value → config error code; hot-reload like the rest); Test: `local_config.rs` (each key accepts valid values, rejects invalid, round-trips through `config set`/`get`, survives save with comments).

**Interfaces:**
- Produces: the config keys the bridge `config` call and the Settings UI read/write via the existing `Request::Config(ConfigOp)`.

- [ ] **Step 1:** Failing tests: `config set ui.theme dark` persists; `config set ui.theme nope` is a config error; `config get ui.language` default is `system`; `notifications.enabled` round-trips.
- [ ] **Step 2:** Run; fail.
- [ ] **Step 3:** Implement recognition + validation; keep `toml_edit` merge (comments/order survive). `lemusync-backend`/`lemusync-security`: no new file surface, values are plain enums/bools, nothing executable.
- [ ] **Step 4:** Tests green.
- [ ] **Step 5:** `just check`; commit; tick; board. Update config-and-cli **Code:**.

### Task 7: bridge devices + activity + config calls, FRB, Dart link

**Files:** Create `crates/bridge/src/link/{devices,activity,config}.rs` (one function per request, short connection + timeout, share `connect`/`exchange` from `calls.rs`); Modify `crates/bridge/src/link/model.rs` (`DeviceDto`, `DeviceSessionDto`, `ActivityEntryDto`, `ConfigValueDto`), `crates/bridge/src/api/daemon.rs` (FRB surface), `app/lib/app/daemon_link.dart` (`DaemonLink.devices()`, `.activity(...)`, `.configGet/List/Set/Unset(...)` returning `CallResult`), `app/test/support/fake_link.dart` (script them); Test: Rust link tests against a real `lemusync_ipc::Server`; Dart `fake_link` round-trips.

**Interfaces:**
- Consumes: Tasks 3, 5, 6 wire shapes.
- Produces: `DaemonLink` methods + DTOs the UI tasks consume. Names: `DeviceDto { id, name, lastSeenMs, thisDevice, sessions }`, `ActivityEntryDto { tsMs, kind, game, emulator, player, device, detail, code }`, `ConfigValueDto`.

- [ ] **Step 1:** Failing Rust test: `devices()` over a temp `Server` returns this device; `activity()` returns entries; `config_set/get` round-trips.
- [ ] **Step 2:** Run; fail.
- [ ] **Step 3:** Implement the link functions, DTOs, FRB surface; regenerate FRB; add `DaemonLink` methods and fake. Errors are `CallResult` with code + localized text (app-shell §Connection). `lemusync-security`: no secret crosses here (config values for `ui.*`/`notifications.*` are not secrets); the S3 secret for Storage still follows 3c's Dart→Rust-once rule in Task 10.
- [ ] **Step 4:** `cargo test` + `flutter test` green.
- [ ] **Step 5:** `just check`; commit; tick; board.

### Task 8: five destinations, shortcuts, theme + locale from config

**Files:** Modify `app/lib/app/destination.dart` (add `activity`, `devices`, `settings` in navigation order), `app/lib/app/app_shell.dart` (render all built destinations in order), `app/lib/app/shortcuts.dart` (Ctrl/Cmd+1–5, Ctrl/Cmd+,), `app/lib/app/app_controller.dart` (read `ui.theme`/`ui.language` via `configGet`, expose `themeMode`/`locale`, refresh on change), `app/lib/design/ls_theme.dart` (map `ui.theme` value → light/dark/hc variants), the app root (apply `themeMode` + `locale`); the Linux tray/deep-link note for `lemusync://settings`; Test: controller test (config value → themeMode/locale), shortcut test, a golden per new theme variant on an existing screen.

**Interfaces:**
- Consumes: Task 6 keys, Task 7 `configGet`.
- Produces: `Destination` with five values; `AppController.themeMode`, `.locale`. **A destination is only shown once its screen exists** — this task wires the enum and shortcuts but each screen task (9, 13, 14) flips its own destination visible; until then Settings/Activity/Devices are not in the bar (F2). Confirm with the reviewer that no empty destination renders.

- [ ] **Step 1:** Failing tests: `ui.theme=dark` → `ThemeMode`/token set is dark; `ui.language=es` → `Locale('es')`; `system` follows the platform; Ctrl/Cmd+, targets Settings.
- [ ] **Step 2:** Run; fail.
- [ ] **Step 3:** Implement enum, shortcuts, theme/locale plumbing, live refresh on config change. Keep `deep_link.dart` pure; add `lemusync://settings` → Settings.
- [ ] **Step 4:** Tests green; new goldens opened and checked.
- [ ] **Step 5:** `just check` + `flutter test`; commit; tick; board. As built: app-shell §Destinations, §Desktop window.

### Task 9: Settings shell + Players + Language + About

**Files:** Create `app/lib/screens/settings/settings_screen.dart` (the Settings destination: a list of sub-pages Players · Storage · Emulators · Notifications · Language · Advanced · About, adaptive master-detail like Games), `settings/players_page.dart`, `settings/language_page.dart`, `settings/about_page.dart`, `settings/settings_controller.dart`; Modify the Settings destination to become visible; Test: controller + each page against `fake_link`; goldens at the three size classes for the Settings index.

**Interfaces:**
- Consumes: Tasks 7, 8. Players reuses `playersList`/`playersAdd` (3c). Language writes `ui.language` via `configSet` and the app applies it live (Task 8). About reads version/repo from `status`.
- Produces: `SettingsSection` enum + routing other sub-page tasks (10–12) extend.

- [ ] **Step 1:** Failing tests: Settings index lists the seven sections in order; Players lists players and adds one; Language switch writes `ui.language` and flips the app locale; About shows the daemon version.
- [ ] **Step 2:** Run; fail.
- [ ] **Step 3:** Build the shell + three pages. Strings in en + es. `lemusync-ui`: tokens only, semantics, 200 % text, focus order.
- [ ] **Step 4:** Tests + goldens green.
- [ ] **Step 5:** `just check` + `flutter test`; commit; tick; board. As built: navigation §Destinations.

### Task 10: Settings → Storage

**Files:** Create `app/lib/screens/settings/storage_page.dart`; Modify `settings_controller.dart` (storage section); Test: against `fake_link` (view current backend, test/probe, a failed probe shows the coded text; "Change provider" is disabled/explained per D-decision 5); golden.

**Interfaces:** Consumes Task 9 shell; `BackendCard`; `backend_show`/`backend_test` (3c/engine). Secrets (S3) follow 3c's Dart→Rust-once rule; `SecretField`, cleared after the call.

- [ ] **Step 1:** Failing tests: Storage shows the current provider and health; Test runs a probe and shows success/coded failure; editing a non-secret field saves; "Change provider" shows the deferred-migration note.
- [ ] **Step 2–5:** as the pattern (fail → build → green → `just check` → commit → tick → board). `lemusync-security` on the secret path.

### Task 11: Settings → Emulators + Advanced

**Files:** Create `app/lib/screens/settings/emulators_page.dart` (list emulators from `scan`/`grant_list`/`profiles`; per-emulator path override + extra roots via `PathField`; validate shows resolved paths + grants), `settings/advanced_page.dart` (power view of `config list`/`get`/`set`/`unset`; theme override selector writing `ui.theme`; lease ttl and conflict policy with `ConfirmDialog` since they affect sync); Modify `settings_controller.dart`; Test: `fake_link` (override validates and saves; an invalid path shows the coded error; theme selector writes `ui.theme` and applies live; ttl out of range is rejected); goldens.

**Interfaces:** Consumes Tasks 7, 9. `lemusync-emulator-profile` for path/override semantics; `lemusync-security` for paths from the user (grants only on explicit action, B2). Reuses `config` calls (Task 7).

- [ ] **Steps 1–5:** the pattern. Advanced's ttl/conflict changes go through `ConfirmDialog` (Cancel focused).

### Task 12: Settings → Notifications

**Files:** Create `app/lib/screens/settings/notifications_page.dart` (toggles for `notifications.enabled` and each status class, writing config; disabled rows explain when the daemon/tray drives them); Modify `settings_controller.dart`; Test: `fake_link` (each toggle writes its key; the master off disables the rest); golden.

**Interfaces:** Consumes Tasks 6, 7, 9; [status-and-notifications](../../specs/ui/status-and-notifications.md) for the class list.

- [ ] **Steps 1–5:** the pattern.

### Task 13: Activity screen

**Files:** Create `app/lib/screens/activity/activity_screen.dart` (timeline, newest first, lazy; filter chips for sync/conflict/restore/error), `app/lib/design/components/activity_list.dart` (+ gallery entry); Modify the Activity destination to become visible; Test: controller + list against `fake_link` (entries render per kind; filters narrow; empty state; error state); goldens at three size classes + the error/empty states.

**Interfaces:** Consumes Tasks 7, 8. Fetched on open, after an action, and on `last_sync_ms` change (no polling). Each entry's localized text is chosen by `kind`/`code`.

- [ ] **Steps 1–5:** the pattern. Strings en + es. `lemusync-ui`.

### Task 14: Devices screen

**Files:** Create `app/lib/screens/devices/devices_screen.dart` (list of repo devices with `DeviceChip`, name, last seen (relative, "unknown" for format-1), active sessions; this device marked, with a link to its settings); Modify the Devices destination to become visible; Test: controller against `fake_link` (devices render; this device marked; a session shows its game/player; empty/error states); goldens at three size classes.

**Interfaces:** Consumes Tasks 7, 8. `DeviceDto`; relative-time via `format.dart`.

- [ ] **Steps 1–5:** the pattern. Strings en + es. `lemusync-ui`.

### Task 15: Flatpak (SP11) + packaging

**Files:** Create `packaging/flatpak/<app-id>.yml` (manifest: the app + bundled daemon, document/FileChooser portals per [D41](../../decisions.md#d41-a-flatpak-lemusync-reaches-emulator-folders-through-the-document-portal-2026-11-01), no per-emulator `--filesystem`), `packaging/flatpak/<app-id>.metainfo.xml` (AppStream), `.desktop` file, `packaging/store/{en,es}/` listings ([i18n](../../specs/i18n.md)); Modify `.github/workflows/release.yml` + [release §Artifacts](../../specs/release.md#artifacts) note; Test: build the Flatpak here (`flatpak-builder`), `appstreamcli validate` the metainfo, and smoke-test the three V-DESK-2 claims that this machine can prove.

- [ ] **Step 1:** Write the manifest, metainfo, `.desktop`; `appstreamcli validate` passes.
- [ ] **Step 2:** `flatpak-builder` builds the bundle on this CachyOS host; the app launches sandboxed.
- [ ] **Step 3:** SP11 smoke test (what this host proves): the FileChooser portal grants a folder under another app's `~/.var/app/<id>` (e.g. a Cemu/Dolphin folder); the grant survives an app restart; a background `lemusyncd` in the sandbox watches a granted folder through `/run/user/<uid>/doc/`. Record results under [desktop V-DESK-2](../../specs/platforms/desktop.md#verify); move any proven fact into the body with its evidence (W3), leave session-restart/other-machine items as Verify.
- [ ] **Step 4:** release.yml packaging note (Flatpak is a "later" artifact; keep `.deb`/`.rpm`/`.AppImage`/`.tar.gz` as now).
- [ ] **Step 5:** `just check`; commit; tick; board. `lemusync-security` reviews the sandbox permission set (minimal, portal-first, B2) and the supply chain ([security §Supply chain](../../specs/security.md#supply-chain)).

### Task 16: performance + accessibility pass + goldens + M3 gate

**Files:** `app/test/**` golden + perf + a11y tests across the new screens; Modify any screen the pass finds under budget; Test: goldens for every new screen × {compact, medium, expanded} × {light, dark, hc-light, hc-dark} × {en, es} (Linux-rendered, `pump()`); frame-budget perf tests (≤ 8 ms UI+raster, no frame over budget on navigation/scroll/status animation, [design-system §Performance](../../specs/ui/design-system.md#performance)); a11y: semantics labels, focus order, 200 % text, reduce motion, WCAG AA contrast in all four themes.

- [ ] **Step 1:** Add the golden matrix; open and check every new/changed PNG.
- [ ] **Step 2:** Add perf tests; fix any screen over budget (list virtualization, const widgets, cached builders).
- [ ] **Step 3:** a11y sweep; fix gaps.
- [ ] **Step 4:** `just check` + `flutter test` green.
- [ ] **Step 5 (maintainer):** M3 timing — a new user, install → first synced save, unaided, under 3 minutes; goldens pass for every size class, theme and locale; frame budgets met. Record the result; this is the gate. Commit; tick; board.

## Verify

- **V-3D-1** The activity log never adds a sync failure mode (B3). Proven by the Task 4 test that a failed append returns `Ok` and by the reliability suite staying green.
- **V-3D-2** Flatpak portal folder access across `~/.var/app/<id>`, grant persistence across app and session restart, background-daemon watch through `/run/user/<uid>/doc/` — SP11, Task 15; see [desktop V-DESK-2](../../specs/platforms/desktop.md#verify). Session-restart and other-machine items may remain Verify if this host can't prove them.
- **V-3D-3** M3 timing (under 3 minutes) — Task 16 Step 5, the maintainer's run.

## Self-review

- Spec coverage: Settings (9–12), Activity (4,5,7,13), Devices (2,3,7,14), theme override (6,8,11), performance + a11y (16), Flatpak + packaging (15) — every roadmap item for 3d has a task.
- No placeholder destination renders (F2) — Task 8 interface note + reviewer gate.
- Type consistency: `DevicesReport`/`DeviceInfo`/`DeviceSession` (2) → wire (3) → `DeviceDto`/`DeviceSessionDto` (7) → UI (14); `ActivityEntry`/`ActivityKind` (4) → wire (5) → `ActivityEntryDto` (7) → UI (13); `ui.theme`/`ui.language`/`notifications.*` (6) → config calls (7) → Task 8/11/12.
