# Game page: short history, game menu, own banner, resize fix

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking. Also follow the project skills: `lemusync-feature` (always), `lemusync-docs` (Tasks 1, 8), `lemusync-ui` (Tasks 2, 3, 6, 7, 8), `lemusync-security` (Task 4: a new config key, a new file location, a CLI flag).

**Goal:** Make the game page (game detail) on the Games destination calmer and more useful:
1. **Short history.** Each player's history shows the two newest versions, a third one peeking under a fade, and **Show more**.
2. **Resize fix.** Opening a game below 1200 dp and widening the window must move the detail into the side pane. Today it stays a pushed page, and once the window has been below 600 dp the side pane never comes back.
3. **Game menu.** The **Change image** buttons go away. A three-dot menu in the page header holds **Change banner…**, **Rename…**, **Aliases…** and **Game info**.
4. **Own banner.** The page banner gets its own image choice, separate from the card ("cartridge") image, and may be **No banner**. Customizing the card image is out of scope.

**Out of scope (P1):** card image customization in the app (the existing `art.choice.*` key and `lemusync art set` keep working, but the app no longer offers them), syncing names, aliases or art, opening the game's folder, editing the game path from the app.

**Architecture:**
- **Resize:** `AppShell` (`app/lib/app/app_shell.dart:72`) builds the body inside a `Column` below `LsSize.breakpointMedium` and inside a `Row` from it, so crossing 600 dp remounts the whole body, `GamesScreen` included. The new `_GamesScreenState` has `_route == null` and `_pane == null`, so it can no longer remove the pushed detail route (`games_screen.dart:170-190`). Task 2 confirms this with a failing test first (systematic-debugging), then fixes it. The expected fix is a `GlobalKey` on the body subtree in `AppShell`, so the body is reparented, not rebuilt. Task 2 also covers medium (600–1199) → expanded, where the shell keeps its `Row`.
- **History:** UI only. `StreamSection` (`screens/games/stream_section.dart`) owns one expanded flag per stream. `SliverVersionTimeline` (`design/components/version_timeline.dart`) gains an optional limit and a peek row.
- **Banner:** a new device-local config key `art.banner.<emulator>.<game>` = `"<candidate id>" | "custom" | "none"`. Unset means the banner shows the card's image, which is today's behaviour. A banner upload is stored in `<art root>/banner/<emulator>/<game>.<ext>`, where `<art root>` is the same `art_root_of` root the card art uses (`<data_dir>/art`; `HOSTED_ART_ROOT` on Android). It is separate from the card's `custom/`.
  - **Engine:** resolves the banner next to `art_path_for` (`crates/engine/src/art.rs`) and puts it in a new `GameInfo.banner` (`crates/api/src/lib.rs`, `GameInfo`). It is filled in `crates/engine/src/games.rs` beside the `art:` field initializer, which calls `crate::art::art_path_for`.
  - **Bridge:** the app's writes go through the bridge, not the daemon. `crates/bridge/src/link/art.rs` calls `import_custom` itself, then `config::set` on `choice_key(...)`. It checks ids with `valid_choice` and reads the selection through the daemon's `art_plan` (`plan_of`/`listing_of`). The bridge's `games` (`crates/bridge/src/link/calls.rs`, the `art_inside` filter) drops any image path outside its own art root (B2). The banner must get the same filter.
  - **CLI:** `art list` and `art set` gain `--banner`, plus `--none` with `--banner` only (P5).
- **Game data in the app:** the daemon already sends `path`, `source` and `aliases` in `GameInfo`. `LibraryEntry` (`crates/engine/src/library.rs:23`) and the bridge `GameEntry` (`crates/bridge/src/link/model.rs:139`) add `path`, `source`, `aliases` and `banner`. Regenerate FRB (`flutter_rust_bridge_codegen generate` in `app/`, then `just fmt`).
- **Rename and aliases** use the existing `DaemonLink.configSet`/`configUnset` (`app/lib/app/daemon_link.dart:130`, `:133`) on `names.<emulator>.<key>` and `aliases.<alias>`. The engine validates them (config-and-cli §Config file). Then call `AppController.refresh()`. No new request.

**Tech Stack:** Rust 1.99.0, FRB 2.13.0, Flutter 3.47.6. No new packages.

**Spec:** [navigation](../../specs/ui/navigation.md) §Adaptive containers, §Change a game's image, §Restore a version; [game-art](../../specs/ui/game-art.md) §Cache layout and misses, §Choice and custom images, §UI; [config-and-cli](../../specs/config-and-cli.md) §Config file, §Commands (game art, game references, custom names); [design-system](../../specs/ui/design-system.md) §Components, §Performance; [security](../../specs/security.md) §File-system confinement; [i18n](../../specs/i18n.md) §Terminology. Read only the sections a task names.

## Decisions (Task 1 records them)

1. **D78, the banner has its own image.**
   - **Key:** `art.banner.<emulator>.<game>` = a candidate id, `custom` or `none`. Unset means the banner shows the card's image.
   - **Upload:** a banner upload goes to `art/banner/<emulator>/<game>.<ext>`, with the same checks as a card upload (D73, no-symlink open, atomic write).
   - **Candidates:** the banner's candidates are the card's cached candidates, so nothing is downloaded twice.
   - **Display:** `none` shows the page's no-art layout while the card keeps its image. A banner file that is missing, or fails to load, falls back to the no-art layout too, never to the card image.
   - **`GameInfo.banner`:** the resolved file, found by `stat` only, `None` for `none`.
   - **Old daemons:** an older daemon refuses `config set art.banner.*` with `config_unknown_key`. The picker then shows that error, localized, and nothing changes. An older daemon never sends `GameInfo.banner`, so the app shows the card image there, which is the old behaviour.
   - **One root:** `banner_path_for` and the bridge's banner import use the same art root as the card art (`art_root_of`; `HOSTED_ART_ROOT` on Android), so a banner the bridge imports is where `GameInfo.banner` points.
   - **Rejected:** one shared image for card and banner (the user wants them separate); a `none` value for the card (cards always have the title-on-tint fallback, D76).
2. **D79, the game menu and the short history.**
   - **Menu:** one three-dot `MenuAnchor` button in the page header, in the banner's trailing slot or the no-art title row, next to Close. It is in the same place in the side pane and the pushed page (F3). Items, in this order: **Change banner…**, **Rename…**, **Aliases…**, **Game info**.
   - **Menu accessibility:** the button is `LsSize.target`, has a tooltip and semantics label ("More options for {game}"), and works by keyboard (Enter/Space opens it, arrows move, Esc closes and returns focus).
   - **Short history:** a player's history with more than 2 versions shows the 2 newest, then the 3rd clipped to about half its height. A `foregroundDecoration` gradient fades the 3rd from transparent to the page surface. It is excluded from semantics and ignores pointers. Under it is **Show more (N)**, where N is the number of hidden versions. Expanded, it shows every version and **Show less**.
   - **Short history, rules:** no `Opacity` or `ShaderMask` in scrolling content (design-system §Performance). Each stream is expanded on its own, and the state resets when the page closes. Collapsed, there are never more than 2 full rows plus the peek. The current (head) version is never hidden: if it is not among the 2 newest, the 2 full rows are the newest version and the head; the peek is the next newest version not shown.
   - **Rejected:** a fixed-height inner scroll (nested scrolling, jank on touch); paging.

## Global constraints

- Everything in the 3b/3c/3d Global constraints still holds:
  - tokens only, no `Platform.isX` visuals;
  - `LsSize.target` touch targets, semantics labels, reduced motion, 200 % text;
  - goldens on Linux with `pump()`, and `settleFileImages` (`app/test/support/golden.dart:75`) for file images;
  - the architect opens every new or changed PNG;
  - the fake link in every Dart test;
  - W5: only the `Co-Authored-By:` trailer.
- **Test first, with evidence.** Every task writes the failing test before the code. The report pastes the failing run. It also lists at least one **mutation check**: revert or break the fix, show the test fails, then restore.
- **Specs are written once, in Task 1** (Status Decided). Tasks 2–7 don't edit `docs/`. Task 8 sets Status Implemented, fills the Code paths and writes the CHANGELOG entry.
- **File ownership, for the parallel waves:**
  - Task 2 owns `app_shell.dart` and `games_screen.dart`.
  - Task 3 owns `stream_section.dart` and `version_timeline.dart`.
  - Task 4 owns `crates/engine`, `crates/api`, `crates/daemon`, `crates/cli` and `locales/*/lemusync.ftl`.
  - Task 5 owns `crates/bridge` and `app/lib/bridge/`.
  - Task 6 owns `game_detail.dart`, `art_picker.dart` and `game_hero.dart`.
  - Task 7 creates `app/lib/screens/games/game_manage.dart` and touches no existing screen.
  - Arb files: append new keys at the end of the file, no reordering, with each task's own prefix (`history…`, `gameMenu…`, `gameInfo…`). The architect resolves any arb merge conflict.
  - Between Tasks 6 and 8 the menu has only **Change banner…**. That is fine on the feature branch; nothing is released before Task 8.
- **F2:** opening game detail with 50 versions builds at most 3 timeline rows until Show more. Add this to the existing `app/test/perf/game_detail_perf_test.dart` (Task 3 owns it; Task 8 doesn't touch it), within the `xtask/src/budgets.rs` budgets.
- **P6:** every app string goes in `app_en.arb` (with `@description`) and `app_es.arb`, and every CLI line in both `.ftl` files. Neutral Latin American Spanish, "tú". `cargo xtask i18n-check` green.
- **Worktree agents:** start with `git checkout -q -B <task-branch> game-manage` and check `git log -1` shows the SHA given in the brief. Never edit `docs/progress/README.md`. Commit on your task branch only. Never push or merge.

## Tasks

**Order:**
1. Task 1 first (the gate).
2. Tasks 2, 3 and 4 in parallel.
3. Task 5 after Task 4 is merged.
4. Tasks 6 and 7 in parallel after Task 5.
5. Task 8 last.

Each task gets a builder, then a ruthless reviewer, then a fixer only if the review found something. No agent works on two tasks.

### Task 1: specs and decisions (gate)

**Files:** Modify `docs/decisions.md` (D78, D79), `docs/specs/ui/game-art.md` (§Cache layout: `art/banner/`; §Choice and custom images: `art.banner.*`; §UI: the header uses the banner, the menu replaces **Change image**, the picker has a banner mode with **No banner**), `docs/specs/ui/navigation.md` (§Change a game's image → "Change a game's banner" via the menu, plus Rename, Aliases and Game info flows; §Adaptive containers: the resize behaviour across 600 dp too; §Restore a version: the short history), `docs/specs/config-and-cli.md` (§Config file `art.banner.*`; §Commands game art: `--banner`, `--none`; settable keys table), `docs/specs/ui/design-system.md` §Components (`VersionTimeline` limit and peek), `docs/specs/i18n.md` §Terminology (banner = "portada", alias = "alias", game info = "información del juego", show more/less = "ver más"/"ver menos").

- [x] **Step 1:** Write D78 and D79 as above, with their Rejected lines.
- [x] **Step 2:** Update the specs. State each fact once and link to it.
- [x] **Step 3:** `cargo xtask docs-check` and `just check` green. Commit and tick.

### Task 2: resize between pushed page and side pane

**Files:** Modify `app/lib/app/app_shell.dart` and `app/lib/screens/games/games_screen.dart` (only if needed). Test: `app/test/screens/games/games_screen_test.dart`, `app/test/app/app_shell_test.dart`.

- [x] **Step 1:** Write failing widget tests that drive the real `AppShell` with the Games body, using `tester.view.physicalSize`. Each starts on game X and checks where game X's detail ends up:
  - (a) open at 500 dp → 1400 dp: the side pane shows X and no `GameDetailPage` route is left;
  - (b) open at 900 dp → 1400 dp: same;
  - (c) open at 1400 dp → 900 dp → 1400 dp: pane → page → pane;
  - (d) open at 1400 dp → 500 dp → 1400 dp: pane → page → pane;
  - (e) after (d), Back or Close returns focus to X's card.
  Paste the results. (b) and (c) may already pass: the shell keeps its `Row` from 600 dp, and `didChangeDependencies` (`games_screen.dart`) handles crossing 1200 dp. Report which cases really fail, and never change code for a case that passes.
- [x] **Step 2:** Find the root cause before fixing. Confirm the remount below 600 dp: `app_shell.dart` swaps `Column` for `Row`, so a new `_GamesScreenState` has `_route == null` while the old pushed route stays on the outer Navigator. Fix it at the root: a `GlobalKey` on the shell body, or the smallest change that makes the failing tests pass.
- [x] **Step 3:** Mutation check: remove the fix, see the tests fail, restore. `just check` green. Commit.

### Task 3: short history

**Files:** Modify `app/lib/design/components/version_timeline.dart` (optional `limit`, peek row), `app/lib/screens/games/stream_section.dart` (StatefulWidget with the expanded flag, Show more / Show less), arb files (`historyShowMore` with a count placeholder, `historyShowLess`). Test: `app/test/design/components/version_timeline_test.dart`, a new `app/test/screens/games/stream_section_test.dart` (don't edit `game_detail_test.dart`, Task 6 owns it), `app/test/perf/game_detail_perf_test.dart`, goldens (collapsed and expanded, light, dark, es, 200 % text, compact), perf case as in Global constraints.

- [x] **Step 1:** Write failing tests, each with its own expectation:
  - 1 or 2 versions: all shown, no button;
  - 3 versions: 2 rows, a peek, **Show more (1)**;
  - 10 versions: 2 rows, a peek, **Show more (8)**;
  - tap Show more: all 10 rows, **Show less**;
  - the peek row has no semantics node and no Restore tap target;
  - head version 5th of 10: full rows are the newest version and the head, then the 2nd newest as the peek, and **Show more (8)** (N is always the number of versions minus 2);
  - two players expand on their own;
  - lazy: only 3 rows are built for 50 versions.
- [x] **Step 2:** Implement per D79. The fade colour is the surface the detail page is painted on; read it from `LsColors`, never a literal. No `Opacity`, no `ShaderMask`. Expanding is instant under reduced motion. Otherwise use the motion tokens or no animation at all (KISS).
- [x] **Step 3:** Goldens; the architect opens every PNG. Mutation check. `just check` green. Commit.

### Task 4: banner choice in the engine, API, daemon and CLI

**Files:** Modify `crates/engine/src/art.rs` (`banner_path_for`, `import_banner(root, emulator, key, path)` writing `<root>/banner/<emulator>/<game>.<ext>`, `valid_banner_choice` accepting `none`, the banner choice in `ArtGamePlan` and `listing` with `custom` meaning the banner file; export them from the engine crate for the bridge), `crates/engine/src/config_keys.rs` (`art.banner.<emulator>.<game>`, values per D78), `crates/engine/src/games.rs` (fill `banner` next to the `art:` field initializer), `crates/engine/src/library.rs` (`LibraryEntry`: `path`, `source`, `aliases`, `banner`), `crates/api/src/lib.rs` (`GameInfo.banner`, `#[serde(default, skip_serializing_if = "Option::is_none")]`; banner choice in the `art_plan` report), `crates/daemon/src/run.rs` (struct literals), `crates/cli/src/art_cmd.rs` (`--banner` on `list` and `set`; `--none` only with `--banner`, otherwise a usage error), `locales/en/lemusync.ftl` and `locales/es/lemusync.ftl`. Test: `crates/engine/tests/art.rs`, config key tests, `crates/cli/tests/cli.rs`.

- [x] **Step 1:** Write failing tests:
  - unset banner = the card's file;
  - `none` = `None` while `art` is still `Some`;
  - a candidate id = that cached file;
  - `custom` = the `art/banner/` file, never `art/custom/`;
  - a missing chosen file = `None`, not the card's file;
  - an invalid value is refused by `config set` and leaves the file byte-identical;
  - a banner import doesn't touch `art/custom/`;
  - a symlinked `art/banner/<emu>` is refused (B2);
  - the CLI `art set <game> --banner --none` writes `none`, and `art set <game> --none` is a usage error;
  - `art list <game> --banner --json` marks the banner choice;
  - `LibraryEntry` carries `path`/`source`/`aliases`/`banner` from `GameInfo`.
- [x] **Step 2:** Implement. Validate `emulator` and `key` with `check_target` before any path join (D72). Use the same no-symlink open, size cap and atomic write as `import_custom`. Older-daemon compatibility: the new `GameInfo` field is optional on the wire.
- [x] **Step 3:** Mutation check. `cargo test --workspace`, clippy and `just check` green. Commit.

### Task 5: bridge and Dart model

**Files:** Modify `crates/bridge/src/link/model.rs` (`GameEntry`: `path: Option<String>`, `source: Option<String>` (`"config"`, `"emulator"`, `"scan"`, or `None` for a game known only from the repo), `aliases: Vec<String>`, `banner: Option<String>`), `crates/bridge/src/link/calls.rs` (filter `banner` with `art_inside` exactly like `art`), `crates/bridge/src/link/art.rs` (`listing_of`, `import` and `choose` take `banner: bool`: banner key instead of `choice_key`, `valid_banner_choice` instead of `valid_choice`, `import_banner` instead of `import_custom`, the listing's `selected` from the banner choice), `crates/bridge/src/link/art_model.rs` if the listing DTO needs it, `crates/bridge/src/api/daemon.rs` (`art_listing`, `art_import`, `art_choose` gain `banner: bool`), regenerate `app/lib/bridge/`, `app/lib/app/daemon_link.dart` (interface and real link), and both fakes: `app/test/support/fake_link.dart` and `_FakeLink` in `app/test/app/daemon_link_test.dart`. Test: bridge unit tests, `app/test/app/daemon_link_art_test.dart`.

- [x] **Step 1:** Write failing tests:
  - Rust `From<&LibraryEntry>` maps all four fields;
  - `art_choose(banner: true, id: "none")` sets `art.banner.*` to `none`;
  - `art_choose(banner: false, id: "none")` is refused;
  - a banner path outside the bridge's art root comes back `None` from `games` (B2);
  - `art_import(banner: true)` writes under `<root>/banner/`, and `art/custom/` is untouched;
  - Dart: the fake link records the `banner` flag.
- [x] **Step 2:** Implement and regenerate FRB, then `just fmt`. Update every Dart call site of `artListing`, `artImport` and `artChoose` to pass `banner: false`, so behaviour is unchanged until Task 6. Fix every `GameEntry(...)` constructor in tests: new fields are named and have defaults where FRB allows; otherwise update the test helpers.
- [x] **Step 3:** Mutation check. `just check` green. Commit.

### Task 6: banner picker, header and the menu button

**Files:** Modify `app/lib/screens/games/game_detail.dart`, `app/lib/screens/games/art_picker.dart`, `app/lib/design/components/game_hero.dart` (if the trailing slot needs room for two buttons), arb files (`gameMenuTooltip`, `gameMenuChangeBanner`, `gameMenuRename`, `gameMenuAliases`, `gameMenuInfo`, `artNoBanner`, `artBannerTitle`; remove `artChange` only if nothing else uses it). Test: `game_detail_test.dart`, `art_picker_test.dart`, goldens for the header with the menu (banner and no-art, pane and page, open menu, compact, es, 200 % text).

- [x] **Step 1:** Write failing tests:
  - no **Change image** button anywhere on the page;
  - one menu button with tooltip and semantics label, in the banner and in the no-art row, in both pane and page;
  - the menu lists the four items in D79 order, and only **Change banner…** acts in this task (the other three call injectable callbacks `onRename`, `onAliases` and `onInfo` that are null until Task 8; a null callback hides its item);
  - keyboard: focus the button, Enter opens it, Esc closes it, focus returns;
  - the header uses `game.banner`, not `game.art`; with `banner == null` and `art != null`, the no-art layout shows;
  - the picker in banner mode shows a **No banner** tile/button that calls `artChoose(banner: true, id: 'none')`, and Upload/Use automatic/candidates all pass `banner: true`;
  - the picker title says banner;
  - `config_unknown_key` from `artChoose` (an older daemon) shows localized text and changes nothing.
- [x] **Step 2:** Implement. The picker keeps one code path with a `banner` flag (F3: the same steps).
- [x] **Step 3:** Goldens; the architect opens every PNG. Mutation check. `just check` green. Commit.

### Task 7: game info, rename and aliases dialogs

**Files:** Create `app/lib/screens/games/game_manage.dart` with `Future<void> showGameInfo(BuildContext, dto.GameEntry, {Clock clock})`, `Future<bool> showRenameGame(BuildContext, dto.GameEntry)` and `Future<bool> showGameAliases(BuildContext, dto.GameEntry)`. Each is a dialog from `LsSize.breakpointMedium` and a bottom sheet below it, like `showArtPicker`. Modify the arb files (`gameInfo…`, `gameRename…`, `gameAliases…` keys). Test: `app/test/screens/games/game_manage_test.dart` plus goldens (each dialog, light, dark, es, compact, 200 % text).

- [x] **Step 1:** Write failing tests for each dialog.
  - **Game info** shows, each with a label:
    - display name, emulator (mark + id) and game key (with Copy);
    - game file path (with Copy), or "No game file on this device" when `path == null`;
    - where it was found (`source` localized: "Set in LemuSync", "Emulator's game folder", "Scanned folder", or "Synced from another device" for `null`);
    - aliases (or "None");
    - each player with its last sync time (`relative`).
    Copy uses `Clipboard.setData` and shows a SnackBar. Long paths wrap (no ellipsis that hides the file name).
  - **Rename:**
    - a text field prefilled with the display name;
    - Save calls `configSet('names.<emu>.<key>', [text])`;
    - **Use detected name** calls `configUnset('names.<emu>.<key>')`, shown only when `configGet('names.<emu>.<key>')` is set;
    - an empty name disables Save;
    - the config key uses the game key lowercased (`names.<emu>.<key lowercase>`; config-and-cli lowercases name keys), with a test on a mixed-case Dolphin key;
    - an error shows the localized text by code (`setupErrorText` or the call-error helper used in `game_detail.dart`) and keeps the dialog open;
    - success returns true, and the caller refreshes.
  - **Aliases:**
    - lists `game.aliases`, each with Remove (`configUnset('aliases.<a>')`);
    - an Add field calls `configSet('aliases.<a>', ['<emu>/<key>'])`;
    - the field checks `^[a-z0-9][a-z0-9_-]{0,31}$` locally first (as you type, a hint, not an error until Add);
    - `alias_taken` and other errors show localized text;
    - success refreshes the list from the returned games (call `AppScope.of(context).refresh()` and read the entry again).
  - Each dialog also shows the matching CLI line (`lemusync games name …`, `lemusync games alias …`) where there is a terminal, the way `game_detail.dart` hides it on Android (`needsApply`).
- [x] **Step 2:** Implement with design-system components only (`ConfirmDialog` patterns, `LsSurface`). Use `LsSize.target` targets, semantics, keyboard (Enter saves, Esc cancels).
- [x] **Step 3:** Goldens; the architect opens every PNG. Mutation check. `just check` green. Commit.

### Task 8: wire the menu, perf, close the docs

**Files:** Modify `app/lib/screens/games/game_detail.dart` (pass `onRename`, `onAliases` and `onInfo` to the Task 7 dialogs, then `AppController.refresh()` on true), `app/test/perf/`, the docs from Task 1 (Status Implemented, Code paths), `CHANGELOG.md` `[Unreleased]`. Test: `game_detail_test.dart` (each item opens its dialog; rename refreshes and the header shows the new name), an integration-style widget test of the whole flow at compact and expanded: open game → menu → Rename → Save → title changes. The fake link returns the new name from `games` after `refresh()`; assert the title comes from that, not from local state.

- [ ] **Step 1:** Write failing tests, then wire.
- [ ] **Step 2:** Docs: every Task 1 spec says what was built (As built) with code paths. CHANGELOG entry. `cargo xtask docs-check`, `just check` green. Commit and tick.
