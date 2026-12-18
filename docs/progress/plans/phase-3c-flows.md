# Phase 3c, flows

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking. Also follow the project skills: `lemusync-feature` (always), `lemusync-docs` (every task), `lemusync-ui` (Tasks 5–13), `lemusync-security` (Tasks 2, 3, 4, 9: IPC client, secrets crossing the bridge, paths from the user).

**Goal:** Every user flow in [navigation §Flows](../../specs/ui/navigation.md#flows) except the power and Settings flows works in the desktop app: game detail with history and **Restore**, **Resolve conflict**, **Play** with the lease and conflict questions, **Lease warning**, **First run (create)** and **Join existing**. After 3c a new user can go from a running daemon to a first synced save without the terminal, which is what M3 measures ([roadmap](../roadmap.md#phase-3-flutter-app-desktop)). Third of the four Phase 3 plans. Linux first, no per-OS visual branch.

**Architecture:** Same shape as 3b ([app-shell](../../specs/ui/app-shell.md)): Flutter → FRB → `crates/bridge/src/link/` → `lemusync_ipc::Client` → `lemusyncd`. The daemon already serves every request these flows need (`history`, `restore`, `conflicts`, `resolve`, `lease_status`, `lease_release`, `play` + `answer`, `init`, `join`, `backend_add_fs`, `backend_add_s3`, `grant_add`, `grant_list`, `scan`, `players_add`, `players_list`, `accounts_map`, `confirm_first_sync`: `crates/api/src/wire.rs`, `crates/engine/src/remote.rs`), so 3c adds **no protocol and no engine code**; if a task finds it needs one, it stops and reports. The bridge gains one call per request (one short connection each, each with a timeout, as `link/calls.rs`) and one **play session**: `play` keeps its connection open, streams `play_event` and `prompt` frames, and takes one `answer` per prompt on the same connection (`crates/cli/src/daemon_client.rs` `play` is the reference client). Dropping the session's connection gives the daemon's non-interactive answer for every later question, and the session still uploads and releases its lease (architecture §Process model), so closing the app mid-game is safe. In Dart, flows are pushed routes over the 3b shell (`Navigator` pages, still no router package: P1), each with its own small controller tested against `FakeDaemonLink`.

**Tech Stack:** as 3b (Rust 1.99.0, FRB 2.13.0, Flutter 3.47.6). One new Dart package, `file_selector` ([D48](../../decisions.md#d48-the-app-picks-folders-with-file_selector-2026-11-26)), added in Task 11 where it is first used; nothing else.

**Spec:** [navigation](../../specs/ui/navigation.md) §Flows, §Adaptive containers; [app-shell](../../specs/ui/app-shell.md); [design-system](../../specs/ui/design-system.md) §Components, §Accessibility; [security](../../specs/security.md) §Local IPC, §Credentials, §File-system confinement; [sync-model](../../specs/sync-model.md) (conflicts, leases, restore); [players-and-accounts](../../specs/players-and-accounts.md) §Discovery; [config-and-cli](../../specs/config-and-cli.md) §Commands (the CLI is the behavioural reference for each flow); [i18n](../../specs/i18n.md) §Terminology. Read only the sections a task names.

## Decisions for the maintainer (Task 1 records the answers)

Answered 2026-11-26: 1 → [D46](../../decisions.md#d46-secrets-typed-in-the-desktop-app-cross-the-bridge-once-dart-to-rust-2026-11-26), 2 → [D47](../../decisions.md#d47-the-apps-first-run-offers-s3-compatible-storage-and-a-local-folder-google-drive-waits-for-its-login-in-the-app-2026-11-26), 3 → [D48](../../decisions.md#d48-the-app-picks-folders-with-file_selector-2026-11-26), 4 → [D49](../../decisions.md#d49-first-run-has-no-game-picking-and-no-device-naming-for-now-2026-11-26), each as proposed. 5 is the proposed default until the maintainer says otherwise. The text below is kept as asked.

1. **Secrets typed in the app cross the bridge (Dart → Rust).** The passphrase, the recovery key and the S3 secret key are typed in a Flutter field, so they exist as a Dart `String` (immutable, garbage-collected, cannot be zeroed) until the bridge turns them into `lemusync_api::Secret`. *Proposed:* accept, with mitigations: the field is obscured, has no autofill or suggestions, is cleared and its controller disposed right after the call, is never put in `AppState`, logs or exceptions, and the Rust side wraps it in `Secret` at the FRB boundary. This extends 3b's "no secrets cross the bridge" (which stays true for everything Rust → Dart) and security §Local IPC. The recovery key from `init` is the one secret that goes Rust → Dart, to be shown once.
2. **Storage choices in the app's first run.** Google Drive's login is CLI-only while the daemon runs (`daemon_running_oauth`, [D28](../../decisions.md)). *Proposed:* the app offers **S3-compatible (R2)** and **Local folder** in 3c; Google Drive is not shown until its login works from the app (3d or later; F2: nothing half-wired). The CLI keeps all three (P5 holds: the app is a subset until then, the CLI is not).
3. **Folder picker.** The local-folder backend and "grant a folder the scan did not suggest" need a path. Flutter has no folder dialog. *Proposed:* add `file_selector` (flutter.dev first-party, `getDirectoryPath`, Linux/macOS/Windows; Linux through the XDG portal or GTK). The scan's suggested grants are confirmed with one tap and need no picker. Alternative: a typed path field only (`PathField`), no package.
4. **"Pick games" and "This device (name)" steps.** The engine has no per-game opt-out (a stream is every save the profile finds) and no device-rename request (`init`/`join` name the device). *Proposed:* 3c drops "Pick games" (the found games are shown as a read-only list before the initial sync) and shows the device name read-only; navigation §Flows is changed to match. Adding either later is engine work with its own plan.
5. **Start before 3b's review.** 3b Task 11 Step 5 (the maintainer's live review) is still open. *Proposed:* 3c Tasks 1–4 (spec, bridge, no UI) start now; UI tasks start after the review, and any 3b change it asks for lands first.

## Global constraints

- Everything in 3b's Global constraints still holds (tokens only, no `Platform.isX` visuals, `LsSize.target`, semantics, reduce motion, 200 % text, goldens on Linux only with `pump()`, every new or changed PNG opened, fake link in every Dart test, the Rust side tested against a real `lemusync_ipc::Server` in a temp dir, never the maintainer's socket, W5 trailer only, toolchain PATH).
- **Every write asks first.** Restore, resolve, take over a lease, release a lease and the first sync each go through one confirmation that says what happens to the current save ("your current save will be backed up", navigation §Restore). Play anyway warns that two devices will write the same save. Destructive confirmations default to Cancel.
- **The app never decides for the user what the CLI would ask.** The play session answers a `prompt` only from a user tap; if the sheet is dismissed or the app closes, it answers `Refuse` (or drops the connection, which means the same).
- **Errors are values.** Every new call returns a result type with the daemon's `code` (config-and-cli §Error codes) and a localized text chosen by code; the raw `message` is secondary detail only (app-shell §Connection). Nothing throws to a widget.
- **Paths:** Dart still never receives save or game paths except where the user must see them (the scan's suggested grant folders and the chosen local-folder backend path, which are the user's own folders). Grants are only added by an explicit user action (B2).
- **P6:** every string in `app_en.arb` (with `@description`) and `app_es.arb`; each task lists its keys in its As built note. Neutral Latin American Spanish, "tú". CLI lines stay untranslated code.
- **No polling.** Lists (history, conflicts, leases) are fetched when their screen opens, after an action, and when `last_sync_ms` changes, as Games is.
- Each task ends with `just check` green (plus `cd app && flutter test`), then its commit, with this plan's boxes ticked and its board row updated in the same commit.

## Order

Tasks 1–4 (spec and bridge) run first and need no UI decision. Tasks 5–8 (games flows) after 3b's review. As run on 2026-12-18 (the maintainer asked for unattended work; 3b's review is still open, so any change it asks for lands on top): 5 → 6 → 7 → 8 → 13 (7 and 8 both edit game detail's stream section, so they run in sequence). Tasks 9–12 (setup flows) follow the games flows. Task 13 is the gate: stop and wait for the maintainer. Tasks 9–12 run in the [Phase 4a plan](phase-4a-android-setup.md) instead ([D61](../../decisions.md#d61-android-setup-comes-before-the-rest-of-3c-and-m3-2026-11-29)).

## Android deltas for Tasks 5–8 and 13 (added 2026-12-18, D61–D64)

Phase 4a shipped the Android app before these tasks, so every game flow runs on Android too (F3: same destinations and steps), with these deltas and no others:
- **No CLI lines on Android.** Wherever a flow shows a `lemusync …` line (errors, empty states), pass `cli: null` when `AppScope.pickerOf(context)?.needsApply == true`, as Home and the setup steps do.
- **No Play on Android.** D64: no launching or process detection until Phase 4b. The test is `AppScope.pickerOf(context)?.needsApply == true` (the same signal as the CLI-line rule). `GameCard.onPlay` stays null and game detail shows no Play button there; the lease section still shows who holds a lease (read-only, plus Release for this device's stale lease).
- **Restore and Resolve write the mirror, not Dolphin's folder (D63).** After a successful `restore` or `resolve` on Android, call `AppScope.foldersOf(context)?.refresh()` so Home's Apply banner shows; the done message says the save goes into the emulator's folder after **Apply** (new ARB key `flowAfterApply`, en and es). Desktop is unchanged.
- **Goldens stay Linux-rendered.** Tasks 6, 7 and 8 each add 1 golden with the Android capability set (fake picker, `needsApply: true`) at 390, light, en (Task 6 → 5 PNGs, Task 7 → 3, Task 8 → 5); Task 5 adds none; Task 13 runs its 200 % and 320 px checks with the Android capability set too.
- **Lease terms (every task).** `LeaseDto` has `live` and `ours`: stale = `!live`; held elsewhere = `!ours`; Release shows only when `ours && !live`. `LeaseBadge`'s `age` is computed from `renewedMs`.

## File map

| Path | Responsibility | Task |
|---|---|---|
| `docs/specs/ui/app-shell.md` §Flows as built (3c), `docs/specs/ui/navigation.md` §Flows | Spec of the flows as the app runs them | 1, each task |
| `docs/decisions.md` | D46 (secrets typed in the app), and whatever decisions 2–4 need | 1 |
| `crates/bridge/src/link/model.rs` | New DTOs: `HistoryDto`, `VersionDto`, `ConflictDto`, `HeadDto`, `LeaseDto`, `PlayUpdate`, `PlayQuestionDto`, `PlayAnswerDto`, `ScanDto`, `InstallDto`, `SetupResult`, | 2, 3, 9 |
| `crates/bridge/src/link/flows.rs` (Task 2), `link/setup.rs` (Task 9) | One function per request, one short connection each, with a timeout; `calls.rs` keeps 3b's calls and shares `connect` and `exchange` | 2, 9 |
| `crates/bridge/src/link/play.rs` | `PlaySession`: one connection, events and prompts out, answers in, `Refuse` on drop | 3 |
| `crates/bridge/src/api/daemon.rs` | FRB surface for the new calls and `PlayHandle` | 4, 9 |
| `app/lib/app/daemon_link.dart`, `app/test/support/fake_link.dart` | `DaemonLink` gains the calls and `play`; the fake scripts them | 4, 9 |
| `app/lib/design/components/{version_timeline,lease_badge,conflict_compare,confirm_dialog,wizard_step,secret_field}.dart` | New components from design-system §Components (+ gallery entries) | 5, 10 |
| `app/lib/screens/games/game_detail.dart` | Game detail: streams per player, lease, history, Play | 6 |
| `app/lib/screens/flows/{restore,resolve,play_sheet}.dart` | The three game flows and their controllers | 6, 7, 8 |
| `app/lib/screens/setup/{welcome,storage,passphrase,recovery_key,player,emulators,map_accounts,initial_sync}.dart`, `setup_controller.dart` | First run and Join | 11, 12 |
| `app/test/**` | Controller, flow, component and golden tests | every task |

---

### Task 1: spec, decisions and this plan

**Files:** this plan, `docs/progress/README.md` (board row), `docs/specs/ui/navigation.md` §Flows (decision 4), `docs/specs/ui/app-shell.md` (a §Flows as built (3c) section, planned), `docs/specs/security.md` §Local IPC (decision 1), `docs/decisions.md` (D46 and others the answers need), `docs/specs/ui/design-system.md` (component status).

- [x] **Step 1:** write this plan and its board row (2026-11-26).
- [x] **Step 2:** the maintainer answers decisions 1–5 (1–4 on 2026-11-26, as proposed; 5 stands as proposed). Record each in the spec it changes, and as a decision where it is one (W4). Change any task below the answers affect.
- [x] **Step 3:** `cargo xtask docs-check`; **commit** `docs(app): plan the Phase 3c flows`.

### Task 2: bridge read and write calls for the game flows

**Files:** `crates/bridge/src/link/{flows,flow_model}.rs` (new), `calls.rs` (`connect`, `exchange` shared), `fake.rs` (scripted replies by `cmd`, full request log), tests next to them, `docs/specs/ui/app-shell.md` §Data flow, `docs/specs/architecture.md` §Bridge (surface list).

**Interfaces:** `history(player, emulator, game) → Result<HistoryDto, ConnectionState>`, `conflicts() → Result<Vec<ConflictDto>, ConnectionState>`, `leases() → Result<Vec<LeaseDto>, ConnectionState>`, `restore(player, emulator, game, what)`, `resolve(player, emulator, game, keep)` → `Result<MovedDto, ConnectionState>`, `lease_release(game) → Result<u32, ConnectionState>` (the wire takes the game id only). Errors reuse 3b's `ConnectionState` (`Failed { code, message }` for a daemon error or a timeout), no new error type. No `players()` call: the snapshot already carries the players. Timeouts: reads 30 s (they queue behind a sync), restore and resolve 120 s (V-FLOW-1). DTOs carry ids, names, times, sizes, device names; no paths.

- [x] **Step 1: failing tests** against a real `lemusync_ipc::Server` (the `link/fake.rs` pattern): each call sends the right `Request`, maps the matching `Response`, maps `Response::Error` to `Failed` with its code, maps no listener to `NotRunning`, times out with paused time; DTO conversion keeps every field the screens need and drops paths (destructuring test, as 3b).
- [x] **Step 2:** FAIL. **Step 3:** implement. **Step 4:** `cargo test -p lemusync-bridge`, `cargo xtask layers`, `just check`.
- [x] **Step 5:** docs; tick; board. **Commit** `feat(bridge): add history, restore, conflict and lease calls`.

**As built (Task 2, 2026-11-26):** `link/flows.rs` and `link/flow_model.rs`. The tests and the code were written in one pass, then checked by breaking the code: dropping `emu` from `history`, keeping seconds in `created_ms` and returning 0 from `lease_release` each turned a test red. Both modules `expect(dead_code)` outside tests until Task 4 reaches them. The reports' `warnings` are not mapped (`WarningCode` has no string form without serde, which the bridge doesn't use); Task 6 adds them if a screen needs them.

### Task 3: bridge play session

**Files:** `crates/bridge/src/link/play.rs` (`PlayUpdate`, `start`, `Answerer`), `flow_model.rs` (`PlayStepDto`, `PlayQuestionDto`, `PlayAnswerDto`, `PlayLeaseDto`, `PlayResultDto`), `fake.rs` (scripted `play`), tests, `docs/specs/ui/app-shell.md` §Data flow.

**Interfaces:** `play::start(link, player, emulator, game) → (mpsc::Receiver<PlayUpdate>, Answerer)` (no extra emulator arguments from the app). `PlayUpdate` is `Step(Pulling | WaitingForLease | Playing | Uploading)`, `Question(PlayQuestionDto)`, `Done(PlayResultDto)` or `Failed(ConnectionState)`. `Answerer::answer(PlayAnswerDto)` sends `Request::Answer` on the session's connection; a second answer to the same question is ignored; dropping the `Answerer` or the stream ends the session (the daemon then answers `Refuse` itself). No timeout on the session as a whole (a game runs for hours); a 10 s timeout on connect and handshake only.

- [x] **Step 1: failing tests** with a scripted server: steps arrive in order; a lease question then `Wait`/`PlayAnyway`/`TakeOver` sends the matching `Answer`; a conflict question then `Keep { version }` (`Keep { None }` and every other answer mapped in `flow_model`'s tests); dropping the stream mid-question, or while playing, or dropping the answerer, closes the connection and the server sees EOF; `Done` carries the report; a `Response::Error` becomes `Failed`; a daemon that disappears mid-game becomes `Failed` with `not_running`.
- [x] **Step 2:** FAIL. **Step 3:** implement on the watcher's runtime (`link::runtime()`, V-SHELL-1). **Step 4:** `just check`.
- [x] **Step 5:** docs; tick; board. **Commit** `feat(bridge): run a play session over the daemon link`.

**As built (Task 3, 2026-11-26):** the session runs on the caller's tokio runtime (`tokio::spawn`); Task 4 starts it on `link::runtime()`. A `select!` on the update channel's `closed()` ends the task as soon as the app stops listening, including while the emulator runs. A conflict question carries the whole `ConflictDto`. Tests and code were written in one pass, then checked by breaking the code: without the drain of early answers, and without the stop on `closed()`, three tests turned red. The report's `renewals` and `warnings` are not passed on.

### Task 4: FRB surface and Dart link

**Files:** `crates/bridge/src/api/daemon.rs`, regenerated `app/lib/bridge/`, `app/lib/app/daemon_link.dart`, `app/test/support/fake_link.dart`, tests.

**Interfaces:** `DaemonLink` gains one method per Task 2 call, each returning a `CallResult<T>` (`CallOk` / `CallFailed(ConnectionState)`), and `PlaySession play(...)` (`updates`, `answer`); `FrbDaemonLink` is still the only importer of `bridge/`; `FakeDaemonLink` scripts results and play sessions and records calls. Cancelling the play stream calls the handle's `stop` once (as 3b's `WatchHandle`).

- [x] **Step 1: failing tests** (Dart, fake only): result mapping, play stream cancel → stop once, answer forwarded once. Rust: the new API functions compile through codegen (`flutter_rust_bridge_codegen generate`, no diff after `just fmt`).
- [x] **Step 2–4:** FAIL, implement, `flutter test`, `just check`.
- [x] **Step 5:** docs; tick; board. **Commit** `feat(app): reach the game flows through the daemon link`.

**As built (Task 4, 2026-11-26):** the Rust flow functions return `Result<_, ConnectionState>`; FRB throws the state in Dart and `guard` (`app/lib/app/call_result.dart`) turns it back into a value. `PlayHandle` (`api/daemon.rs`) starts `play::start` inside `link::runtime()` and forwards updates to the sink until the session ends or `stop`; then it drops the answerer, so a late `answer` returns false. Rust tests: a play without a daemon fails and takes no answer; `stop` on a question makes the fake daemon see the hang-up. Dart tests: `guard` mapping, the session starts only on listen, answers reach the handle, cancel stops it once (removing the stop turns that test red). `link::fake` became `pub(crate)` for the API test. The three `expect(dead_code)` from Tasks 2–3 are gone. Regenerating also reordered imports in three unchanged generated files; those were restored.

### Task 5: components for the game flows

**Files:** `app/lib/design/components/{version_timeline,lease_badge,conflict_compare,confirm_dialog}.dart`, gallery entries, widget tests and goldens, `docs/specs/ui/design-system.md` §Components and §Code paths.

**Interfaces:** `VersionTimeline(versions, onRestore)`: newest first, device, time, size, "current" marker; lazy. `LeaseBadge(device, age, stale)`: "In use on {device} · {age}" with an icon, stale says so (not color alone). `ConflictCompare(heads, onChoose)`: one column per head (device, time, size, files), side by side at ≥ 600 dp, stacked below. `ConfirmDialog(title, body, confirmLabel, destructive)`: Cancel is the default focus. It replaces the private `_ConfirmDialog` in `app/lib/screens/home/apply_banner.dart` and the confirm `AlertDialog` in `app/lib/screens/setup/map_accounts_step.dart`, so the design system has one confirm; their existing tests stay green.

- [x] **Step 1: failing tests:** semantics labels, 200 % text at 320 px, keyboard focus order, Cancel focused first, lazy timeline with 1000 versions. Goldens: each component at 390 and 900, light and dark, en (8 PNGs), opened and reviewed.
- [x] **Step 2–4:** FAIL, implement with tokens only, `cargo xtask brand --check`, `just check`.
- [x] **Step 5:** docs; tick; board. **Commit** `feat(design): add the timeline, lease, compare and confirm components`.

**As built (Task 5, 2026-12-18):** the four components take plain preformatted values (`TimelineVersion`, `CompareHead`), so none imports the bridge. New ARB keys (en and es): `leaseInUse`, `leaseStale`, `timelineCurrent`, `timelineRestore`, `compareChoose`, `compareChooseFor`, `compareFiles`, `confirmCancel`. New icon `LsIcons.stale`. 11 widget tests and 16 goldens (four components, 390 and 900, light and dark, en). The apply banner and the account mapping replace confirmation use `ConfirmDialog`; the mapping's three-way conflict dialog stays an `AlertDialog` (it is not a confirmation). Review fixes: key `timelineRestoreFor` added (en and es) and `foldersApplyCancel` removed (unused); `SliverVersionTimeline` added (`VersionTimeline` wraps it); `ConflictCompare` got an optional `footer` and stacks when there are not exactly two heads.

### Task 6: game detail and Restore

**Files:** `app/lib/screens/games/game_detail.dart`, `app/lib/screens/flows/restore.dart` (+ controller), `games_screen.dart`/`game_grid.dart` (pass the existing `GameCard.onTap`, don't add a callback; cards become focusable: 3b's pinning test changes), tests, `docs/specs/ui/app-shell.md`, navigation §Restore.

**Flow:** Games → card → detail (pushed full screen below 1200 dp; side pane at ≥ 1200 dp, navigation §Adaptive containers) → one section per player stream (`LeaseBadge` when a lease is held elsewhere, last version, History) → version → **Restore** → `ConfirmDialog` ("your current save will be backed up") → progress (`TransferProgress` for that game) → done banner, list refreshed. With several players the detail asks "which player" by showing each stream separately (no hidden default). Restore's `what` is `VersionDto.id`; `history`'s local `backups` are not listed in 3c. The stream section exposes a trailing action slot per stream, which Tasks 7 (Resolve) and 8 (Play, lease actions) fill.

- [x] **Step 1: failing tests** (fake link): open detail from card tap and from keyboard (Enter); side pane at 1200; history loads on open and on `last_sync_ms` change; Restore asks, Cancel does nothing, Confirm calls `restore` once with the right ids; error code → localized text + `lemusync history` line; Back returns focus to the card. Goldens: detail at 390 and 1400, light, en and es (4 PNGs).
- [x] **Step 2–4:** FAIL, implement, checks.
- [x] **Step 5:** docs; tick; board. **Commit** `feat(app): show game detail and restore a version`.

**As built (Task 6, 2026-12-18):** `GameDetail` (`screens/games/game_detail.dart`), `StreamSection` (`stream_section.dart`, one sliver group per player stream with a `trailing` slot; `GameDetail.streamActions` fills it, null until Tasks 7 and 8) and `RestoreController` (`screens/flows/restore.dart`). `GameGridSliver` takes `onOpen`, which becomes each card's `onTap` (`GameCard` is unchanged); 3b's "cards are not focusable" test now pins the opposite. Below 1200 dp the detail is a pushed `GameDetailPage`; from 1200 dp `GamesScreen` shows it in a side pane with a Close button (`LsSize.breakpointExpanded`). History and leases load on open and when `last_sync_ms` changes; the lease badge shows only for a lease held elsewhere (`!ours`, stale = `!live`). A failure shows `setupErrorText` and, off Android, `lemusync history <game> --emu <e> --as <player>`. After a restore on Android the done banner is `flowAfterApply` and `FoldersController.refresh()` runs. "Progress for that game" is the busy line with `ProgressRing` plus the card's own live-transfer status; there is no separate `TransferProgress` widget. New ARB keys (en and es): `detailPlayerHeading`, `detailHistoryTitle`, `detailLoading`, `detailEmpty`, `detailClose`, `restoreConfirmTitle`, `restoreConfirmBody`, `restoreBusy`, `restoreDone`, `flowAfterApply`. 13 widget tests and 5 goldens (390 and 1400, light, en and es, plus Android 390 en). Review fixes: resizing across 1200 dp keeps the detail (pushed route or pane); the grid is no longer rebuilt when the pane opens; Close returns focus to the opener; `GameCard.selected` marks the open game (gallery entry added); history also reloads when the game's players change; the restoring player lives in `RestoreController.player`; `formatBytes` moved to `app/lib/app/format.dart`; `SetupError` and `setupErrorText` moved to `screens/call_error.dart`; the test harness hides the debug banner, so the five detail goldens and the gallery cards goldens were regenerated.

### Task 7: Resolve conflict

**Files:** `app/lib/screens/flows/resolve.dart` (+ controller), Home's attention banner (conflicts → opens the flow), game detail (a conflicted stream shows "Resolve"), `AppState.cardStatus` (a conflicted stream's card shows `attention`: closes the 3b gap noted in app-shell §App state), tests, docs.

**State:** add `final List<ConflictDto> conflicts` to `AppState` (copyWith, ==, hashCode). `AppController` fetches `link.conflicts()` on the snapshot and whenever `status.conflicts` changes. `cardStatus` returns `attention` when a conflict matches the entry's `emulator` and `game == key` (case-insensitive). Update app-shell §App state's gap note.

**Flow:** Home attention item or game detail → `ConflictCompare` → choose → `ConfirmDialog` ("the other versions stay in history") → `resolve` → done. With several conflicts, Home's item opens a list first.

- [x] **Step 1: failing tests:** conflicts fetched on open and when `status.conflicts` changes; choose → confirm → `resolve` with the chosen head; cancel → nothing; card shows attention only for the conflicted game; error mapping. Goldens: compare at 390 and 900, light, en (2 PNGs).
- [x] **Step 2–4, Step 5:** as above. **Commit** `feat(app): resolve a conflict`.

**As built (Task 7, 2026-12-18):** `ResolveController`, `ResolvePage`, `ConflictListPage`, `openResolve` and `openResolveFor` in `screens/flows/resolve.dart`. `AppController.refreshConflicts()` does the fetch (skipped, list cleared, when the status has no conflicts) and runs after a resolve. Home's banner gets a Review action; game detail builds the Resolve button itself, next to whatever `streamActions` adds. The page keeps the conflict it opened with if the list no longer has it (so the done banner stays). New ARB keys (en and es): `resolveAction`, `homeConflictsReview`, `resolveTitle`, `resolveListTitle`, `resolveIntro`, `resolveConfirmTitle`, `resolveConfirmBody`, `resolveConfirmKeep`, `resolveBusy`, `resolveDone`, `resolveNone`, `flowDone`. 10 widget tests and 3 goldens (compare at 390 and 900, light, en; Android 390 after a resolve). Tests were written after the code in this run.

**Review fixes (2026-12-18):** conflicts also refetch when `last_sync_ms` changes with conflicts present; a failed fetch sets `AppState.conflictsError` and the Home banner shows Try again plus the error instead of a dead end; `GameDetail` builds `[Resolve, ...streamActions]` in a `Wrap`. Home's attention goldens changed (the banner now has an action). New tests: stale answer with a `Completer`, same-count swap, retry after failure, double tap, exact resolve args, Android refresh counts, `cardStatus` cases.

### Task 8: Play and lease warning

**Files:** `app/lib/screens/flows/play_sheet.dart` (+ controller), `GameCard.onPlay` wired for launchable games, game detail Play, lease section (Wait / Play anyway / Take over when stale; Release when this device holds a stale lease, `lease_release`), tests, docs (navigation §Play and §Lease warning as built).

**Flow:** Play shows only when `game.launchable` is true and the platform can launch (not on Android). Default player = the only entry of `AppState.players`; with 2 or more the button reads "Play as…" and opens a player picker, with no implicit default. Play → sheet: pulling → lease question if held elsewhere (Wait / Play anyway / Take over only when stale, Take over and Play anyway confirm) → conflict question (choose a head or play this device's copy) → emulator running (the 3b session overlay takes over Home) → uploading → done. Closing the sheet while the emulator runs keeps the session (the daemon owns it); closing it on a question answers `Refuse`.

- [x] **Step 1: failing tests:** each step renders; each answer sent once; dismissing on a question sends `Refuse`; dismiss while playing does not stop the session; `Done` shows the upload result; `Failed` shows the code text; Play hidden when `launchable` is false and with the Android capability set; "Play as…" only with several players. Goldens: sheet on the lease question at 390 and 900, light, en and es (4 PNGs).
- [x] **Step 2–4, Step 5:** as above. Docs also: navigation §Lease warning says that on Android the detail shows the lease with Release only (D64), and §Play names the default-player rule. **Commit** `feat(app): play a game with lease and conflict questions`.

**As built (Task 8, 2026-12-18):** `PlayController` (`app/lib/app/play_session.dart`, held by `AppController.startPlay` / `activePlay`), `PlaySheet`, `playGame`, `canPlay`, `playLabel` (`screens/flows/play_sheet.dart`). Dismiss on a question answers `Refuse` (not a stream cancel); dismiss while playing leaves the session; each question is answered once; a second Play on the same game reopens the running session, on another game it is refused with a message. Game detail: Play sits in the first stream's slot (the player comes from `AppState.players`, not the stream), Release for `ours && !live` (the lease lookup now also returns our stale lease; `LeaseBadge` got `ours`). `GameGridSliver.onPlay` wires the cards. Tests were written after the code in this run; mutation checks (no `Refuse` on dismiss, no answer-once guard, no Android gate) each turned tests red. 22 widget tests, 5 goldens (lease question at 390 and 900, light, en and es; Android detail 390 en). New ARB keys (en and es): `playAs`, `playPickTitle`, `playBusyOther`, `playSheetTitle`, `playPulling`, `playWaiting`, `playPlaying`, `playUploading`, `playDone`, `playDoneUnchanged`, `playLeaseTitle`, `playLeaseHeld`, `playLeaseStaleHint`, `playWait`, `playAnyway`, `playTakeOver`, `playAnywayTitle`, `playAnywayBody`, `playTakeOverTitle`, `playTakeOverBody`, `playConflictTitle`, `playConflictBody`, `playLocalCopy`, `leaseRelease`, `leaseReleaseTitle`, `leaseReleaseBody`, `leaseOursStale`.

**As built, fixes (Task 8 review, 2026-12-18):** Play per stream (the stream's `player` is the player name `--as` takes) and a header Play for games with no stream; `AppController.finishedPlay` / `dismissPlayResult` and `PlayResultBanner` (`screens/flows/play_result_banner.dart`) on Home and Games; `PlayController` cancels its subscription when finished and tracks `sheetOpen`; failed play shows its CLI line. New ARB keys: `playResultDismiss`, `playResultFailed`. Mutation checks (no cancel on finish, no `sheetClosed`, no seen-dismiss, `sheetOpen` ignored, no stream player, CLI on Android, no dispose, header Play with streams) each turned tests red.

### Task 9: bridge setup calls

**Files:** `link/calls/setup.rs`, `model.rs` (`ScanDto`, `InstallDto`, `AccountDto`, `SetupResult`), `api/daemon.rs`, Dart link and fake, tests, security §Local IPC (decision 1 as built).

**Interfaces:** `init(passphrase) → Result<InitDto { device, recovery_key }, ConnectionState>`, `join_passphrase(p)`, `join_recovery(k)`, `backend_add_fs(path)`, `backend_add_s3(endpoint, bucket, region, access_key_id, secret)`, `grant_add(path)`, `scan() → ScanDto`, `players_add(name)`, `accounts_map(player, emu, id, choice)`, `confirm_first_sync()`. Secret parameters become `Secret` at the FRB function's first line; `InitDto.recovery_key` is the only secret sent to Dart. Timeouts: 120 s for `init`, `join` and `backend_add_s3` (they probe the storage).

- [x] **Step 1: failing tests:** each request shape; a secret never appears in `Debug` of any DTO or error; `Failed.message` from a server that echoes the request does not contain the secret (redaction test); scan maps installs, needed grants and accounts.
- [x] **Step 2–4, Step 5:** as above. **Commit** `feat(bridge): add the setup calls`.

**As built (Task 9, 2026-11-29):** `link/setup.rs` and `link/setup_model.rs` (not `link/calls/setup.rs` and `model.rs`; they follow `flows.rs`). Tests and code were written together. `players_add` and `accounts_map` return `()` and `MapOutcomeDto`; `grant_add` returns the stored path. Secret redaction covers `Failed` and `Refused` messages. Timeouts: 120 s for the probing calls plus `scan`, `accounts_map` and `confirm_first_sync` (they can wait behind a sync), 30 s for the rest.

### Task 10: setup components

**Files:** `app/lib/design/components/{wizard_step,secret_field}.dart` , gallery, tests, goldens, design-system §Components.

`WizardStep(title, body, primary, secondary, step, of)`: same steps in every container; Back keeps entered values except secrets. `SecretField`: obscured, show/hide toggle, no autofill, no suggestions, clears on dispose; strength hint for a new passphrase (length only, no external list).

- [x] **Step 1: failing tests** (semantics, 200 %, focus, the field clears its controller on dispose). Goldens: a wizard step at 390 and 900, light and dark, en (4 PNGs).
- [x] **Step 2–4, Step 5:** as above. **Commit** `feat(design): add the wizard step and secret field`.

### Task 11: First run (create)

**Files:** `app/lib/screens/setup/*`, `setup_controller.dart`, `app/pubspec.yaml` (`file_selector`, pinned; licence in the app's licence list), Home's not-set-up state (its CLI lines stay, plus a "Set up LemuSync" button), tests, docs (navigation §First run as built, app-shell).

**Flow (as decided in Task 1):** Welcome (language) → Create → Storage (S3/R2 or Local folder → details → probe) → Passphrase (twice) → Recovery key (shown once, "I saved it" checkbox before Next; copy button; never stored by the app) → You (player name) → This device (read-only name) → Find emulators (scan → confirm suggested grants) → found games (read-only list) → Initial sync (`confirm_first_sync`, then live progress) → Home.

- [x] **Step 1: failing tests:** every step and its Back; a failed probe stays on Storage with the code text; secrets are cleared after the call and absent from the controller state; the recovery key screen cannot be skipped; an interrupted setup (app closed after `init`) resumes at the right step from the daemon's state (`status` says set up but no player, etc.; V-FLOW-2). Goldens: Storage and Recovery key at 390, light, en and es (4 PNGs).
- [x] **Step 2–4, Step 5:** as above. **Commit** `feat(app): set up LemuSync from the app`.

### Task 12: Join existing

**Files:** `app/lib/screens/setup/{join,map_accounts}.dart`, tests, docs (navigation §Join as built).

**Flow:** Welcome → Join → Storage → Passphrase or recovery key → This device → Find emulators → Map accounts (scan's accounts, proposed by name, confirm; keep/replace when both sides have files, `accounts_map` `NeedsChoice`; [D65](../../decisions.md#d65-join-finds-emulators-before-it-maps-accounts-on-every-platform-2026-11-29)) → Initial sync (pull) → Home.

- [x] **Step 1: failing tests:** both secret kinds; map proposal by name; `NeedsChoice` asks keep or replace with a confirmation on Replace; pull progress. Goldens: Map accounts at 390 and 900, light, en (2 PNGs).
- [x] **Step 2–4, Step 5:** as above. **Commit** `feat(app): join an existing repo from the app`.

### Task 13: golden, accessibility and performance pass, then maintainer review (gate)

As 3b Task 11 for every 3c screen: 200 % text and 320 px in all four themes, semantic order, reduce motion, rebuild budget on the play sheet during 200 progress events, profile build.

- [x] **Step 1–4:** tests, checks, profile build, docs, commit `test(app): add the flow accessibility and rebuild checks`.

**As built (Task 13, 2026-12-18):** `app/test/screens/flows/flow_accessibility_test.dart` (200 % text at 320 px in the four themes, desktop and Android capability set, for game detail, Restore, Release, Resolve, every play step, the result banner and every setup step; 1200 px side pane; play sheet semantic order; reduce motion) and three play-sheet cases in `app/test/perf/shell_perf_test.dart`. 200 % is set on the platform dispatcher as well as the harness, because dialogs and sheets sit above the harness's `MediaQuery`. Fixes: `StreamSection`'s heading plus action slot overflowed by 113 px (a `Wrap` inside a `Row`; now one `Wrap`, goldens unchanged), and `PlayController` rebuilt the sheet on every repeated identical step (200 rebuilds before, 0 after; progress events rebuild the sheet 0 times). Setup screens had no 200 %/320 px check in 3b's pass; they have now (no overflow). `flutter build linux --profile` succeeded; the overlay was not watched. The app-shell spec's Verify section has the results. The accessibility tests were mutation-checked: swapping the dialog buttons, or making `ProgressRing` ignore reduce motion, turns them red; the result-banner cases close the sheet first (a result seen in the sheet shows no banner) and assert the banner text.
- [ ] **Step 5: maintainer review (stop here).** On the PC with the real daemon: restore a version and see the backup; resolve a real conflict (two devices); play a game from the app and from the tray at the same time on two devices to see the lease question; run the first-run flow on a fresh test profile (`LEMUSYNC_TEST_ROOT` daemon, never the real config) to a first synced save and time it against M3's 3 minutes. Say what to change. Tick when approved.

## Verify

- `V-FLOW-1` (Tasks 2, 13): how long `restore` and `resolve` take on the maintainer's real saves through the daemon's one-at-a-time queue; 120 s is a starting timeout.
- `V-FLOW-2` (Task 11, **answered by what the app can see, 2026-11-30**: `status` and the snapshot tell "no repo" (`notSetUp`) from "repo", and the snapshot lists the players; they do not tell grants or a confirmed first sync apart, so a repo without a player resumes at You and a repo with one is treated as finished. A recovery key lost by closing the app after `init` cannot be shown again; confirm on a real daemon): the daemon's `status` tells every partial setup state apart (repo created but no player, no grants, first sync not confirmed), so the wizard can resume. If not, the wizard restarts at the first missing step that `status` can see, and the gap is reported.
- `V-FLOW-5` (4a Task 13): Welcome follows the operating-system language. The planned language selector remains open.
- `V-FLOW-6` (Task 8): the app refuses a second Play on another game, assuming the daemon runs one play session at a time (architecture §Process model says commands run one at a time, D35). Confirm on a real daemon whether a second `play` queues or fails, and that the app guard matches.
- `V-FLOW-3` (Task 3): a play session survives the app closing (the daemon finishes the upload and releases the lease) when started from the app, as it does from the CLI.
- `V-FLOW-4` (Task 9, decision 3): `file_selector`'s Linux folder dialog works under KDE Wayland on the maintainer's PC and inside a future Flatpak (SP11).

## Self-review

- **Coverage:** navigation §Flows: Restore (6), Resolve (7), Play (8), Lease warning (8), First run (11), Join (12). Add emulator and Storage change are Settings flows (3d). Deep links and notifications (3d).
- **No new protocol:** every flow uses a request that exists today; Task 2's DTOs follow the CLI's `--json` shapes.
- **Rules:** B2 (decision 1, secrets cleared, grants only by user action, paths only the user's own); B3 (play survives app exit, timeouts, no polling); F2 (Google Drive hidden until it works, decision 2); F3 (same steps in every container); P5 (every flow has its CLI line on errors); P6; W1; W2; W3 (V-FLOW-1–4); W4 (decisions logged in Task 1).
