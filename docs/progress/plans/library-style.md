# Library style: game page header, cards without art, search and sort

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking. Also follow the project skills: `lemusync-feature` (always), `lemusync-docs` (Tasks 1, 6), `lemusync-ui` (Tasks 2, 3, 5), `lemusync-security` (Task 4: a new config key and a CLI flag).

**Goal:** Bring the Games destination closer to the libraries people praise (Playnite's Helium and Stardust, Pegasus gameOS, RomM, Cartridges) without turning LemuSync into a launcher. Three changes, each shipped end to end (F2):
1. **Game page header.** The game's art fills a wide banner at the top of game detail, with the title, emulator mark and actions over a scrim.
2. **Cards without art.** A card with no image shows the game's title set large on a calm tinted surface, so a library with no art still looks deliberate.
3. **Search and sort** on the Games screen: filter by name or key; sort by attention (default), name or last synced. The sort is saved in config and the search exists in the CLI (P5).

Sync status stays the first thing on every card and on the game page ([design-system §Principles](../../specs/ui/design-system.md#principles) 1).

**Out of scope (P1):** themes, a full-screen controller mode, collections and favourites, "last played" (no play-time data exists yet), alias search (the app's `GameEntry` has no aliases), syncing art.

**Architecture:** Mostly Flutter. The only Rust is one local config key (`ui.games.sort`) in `crates/engine/src/config_keys.rs` and a `--search` filter on `lemusync games` in `crates/cli/src/games_cmd.rs`. No new request, no wire change: search and sort run in Dart over the games the app already has, and the CLI filters its own `GamesReport` locally. The app reads and writes the key with the existing `DaemonLink.configGet`/`configSet` (`app/lib/app/daemon_link.dart:123`, `:130`), as `app/lib/screens/settings/language_controller.dart:41`/`:68` does. The plain `lemusync games` list is printed in the `Cmd::Games { cmd: None }` arm of `crates/cli/src/main.rs:998`, not in `games_cmd::run` (that handles only subcommands).

**Tech Stack:** Rust 1.99.0, FRB 2.13.0, Flutter 3.47.6. No new packages.

**Spec:** [game-art](../../specs/ui/game-art.md) §UI; [design-system](../../specs/ui/design-system.md) §Tokens, §Components, §Accessibility, §Performance; [navigation](../../specs/ui/navigation.md) §Destinations; [config-and-cli](../../specs/config-and-cli.md) §Config file, §Commands (`games`); [brand](../../specs/ui/brand.md) §Palette, §Pipeline; [i18n](../../specs/i18n.md) §Terminology. Read only the sections a task names.

## Decisions (Task 1 records them)

1. **D75, the game page header.** A banner at the top of game detail, 21:9 from `breakpointMedium` up and 16:9 below, capped at 320 dp tall. Horizontal art is cropped to fill it; vertical art is contained whole on `surfaceSunken`. A gradient scrim from `surface` (transparent at the top, opaque behind the text) keeps title and actions at WCAG 2.2 AA over any image; **it reuses `surface`, no new token**. **No live blur** (`ImageFilter.blur` over a large image costs frames on low-end GPUs and the Pi, F2): the image is decoded at its displayed width (`cacheWidth`, quantised to 128 px as `GameCard` does). High-contrast themes drop the image and use a plain surface. No art, or the file fails to load: no banner, and the page keeps today's layout with **Change image** where it is now. Rejected: a blurred full-page backdrop (frame cost, contrast on bright art); colours sampled from the art (a decode pass per game and per-image contrast checks).
2. **D76, cards without art.** The 2:1 recess shows the display title (up to 3 lines, `LsType.title`, ellipsis) over one of six `artTint1`–`artTint6` colour roles, each with an `onArtTint` text role, chosen by FNV-1a 32-bit over the UTF-8 bytes of `'${emulator}/${key}'.toLowerCase()`, then `% 6` → `artTint1`..`artTint6` (exact, so tests can pin it) so a game keeps its colour. The emulator mark stays small in a corner. In the two high-contrast themes every `artTint*` equals `surfaceSunken`. Rejected: per-emulator brand colours (close to trademark dress, D74; also every game of one emulator looks the same); initials only (unreadable for "The Legend of Zelda: …").
3. **D77, search and sort.**
   - **Display name** means `gameTitle(game.name, game.key)` in Dart (what `game_grid.dart:167` shows) and `games_cmd::label` (`crates/cli/src/games_cmd.rs:25`) in Rust.
   - **Search** matches the display name and the key, as you type, and is not saved. Matching folds both sides the same way in Rust and Dart: lowercase, then map the accented Latin letters in a fixed table (á à â ä ã å → a, é è ê ë → e, í ì î ï → i, ó ò ô ö õ → o, ú ù û ü → u, ñ → n, ç → c, plus upper-case forms), then substring. The table and its test vectors live in config-and-cli §Commands (`games`); both test suites copy the same vectors.
   - **Sort** is one of `attention` (default), `name`, `synced`. `attention`: games whose card status (`AppState.cardStatus`, `app/lib/app/app_state.dart:69`) is `LsStatus.error`, then `LsStatus.attention`, then the rest; each group by display name. `name`: by display name, then key. `synced`: newest of `GameEntry.streams[].lastVersionMs` (`BigInt?`) first, never synced (all null) last, ties by name. The order is computed on open, on resume, on a sort change, on a search change, and when the set of game ids changes (a rescan or a new game); otherwise the cached order is reused. Live status updates repaint cards in place and never reorder them mid-session (no cards jumping during a sync, F2).
   - **Saved** in the local key `ui.games.sort = "attention" | "name" | "synced"` (config-and-cli §Config file). The Games screen reads it on open and on resume, like the other `ui.*` keys in `app_controller.dart:75-98`; there is no live watch.
   - **CLI:** `lemusync games --search <text> [--json]` filters the same way over display name and key only (no alias matching, for parity with the app); the CLI order stays by emulator then key, since `games` is offline and has no sync times. The sort is reachable through `config get/set ui.games.sort` (P5).
   - Rejected: sorting in the daemon (a wire change for a view choice, P1); saving the search text (surprising on the next open); NFD normalization (no Dart support without a new package).

## Global constraints

- Everything in the 3b/3c/3d Global constraints still holds: tokens only, no `Platform.isX` visuals, `LsSize.target`, semantics, reduced motion, 200 % text, goldens on Linux with `pump()`, `settleFileImages` (`app/test/support/golden.dart:75`) for file images, every new or changed PNG opened by the architect, fake link in every Dart test, W5 trailer only.
- **Specs are written once, in Task 1** (Status Decided). Tasks 2–5 do not edit docs. Task 6 sets Status Implemented and fills Code paths. This keeps the parallel tasks off the same doc lines.
- **File ownership for the parallel tasks:** tokens (`brand/tokens.toml`, generated `app/lib/design/tokens/`) only in Task 2. Arb files only in Task 5 (Tasks 2 and 3 add no strings). `locales/*/lemusync.ftl` only in Task 4. Goldens: Task 2 regenerates card and Games screen goldens, Task 3 only game detail and hero goldens; the architect merges Task 2 before Task 3 and regenerates any golden that shows both. Task 5 changes the Games screen, its goldens and `shell_perf_test.dart`, so it starts only after Tasks 2 and 4 are merged into `library-style`.
- **F2:** `app/test/perf/shell_perf_test.dart` (40 Games cards) stays within the budgets in `xtask/src/budgets.rs` with search typing and a sort change; opening game detail with a header adds no frame over budget.
- **P6:** every app string in `app_en.arb` (with `@description`) and `app_es.arb`, every CLI line in both `.ftl` files; neutral Latin American Spanish, "tú"; `cargo xtask i18n-check` green.
- Worktree agents: `git checkout -q -B <name> library-style`; never edit `docs/progress/README.md`.

## Tasks

Order: Task 1 first (gate). Then Tasks 2, 3 and 4 in parallel. Task 5 after Tasks 2 and 4 are merged. Task 6 last. Each task: a builder, a ruthless reviewer, a fixer only if needed.

### Task 1: specs and decisions (gate)

**Files:** Modify `docs/decisions.md` (D75–D77), `docs/specs/ui/game-art.md` §UI (header, no-art card), `docs/specs/ui/design-system.md` (§Tokens `artTint*`/`onArtTint`, §Components row `GameHero`; `GamesToolbar` is a screen widget and is described in navigation only), `docs/specs/ui/brand.md` §Palette (the tint roles), `docs/specs/ui/navigation.md` §Destinations (Games: search and sort, `Ctrl/Cmd+F`, Esc), `docs/specs/config-and-cli.md` (`ui.games.sort`; `games --search` with `--json`; the folding table and test vectors), `docs/specs/i18n.md` §Terminology (search = "buscar", sort = "ordenar", needs attention = "requiere atención"), `docs/glossary.md` if a new term appears.

- [x] **Step 1:** Write D75–D77 as above, with Rejected lines.
- [x] **Step 2:** Update the specs; state each fact once and link to it.
- [x] **Step 3:** `cargo xtask docs-check` and `just check` green. Commit; tick.

### Task 2: cards without art

**Files:** Modify `brand/tokens.toml` (`artTint1`–`artTint6` and `onArtTint` per theme, plus a `[[contrast]]` entry `fg = "onArtTint"`, `bg = ["artTint1", …, "artTint6"]`, `kind = "text"`, enforced by the brand xtask in `xtask/src/brand/`), regenerate `app/lib/design/tokens/` (brand §Pipeline), `app/lib/design/components/game_card.dart` (the no-art recess); Test: `app/test/design/components/game_card_test.dart`, `app/test/design/contrast_test.dart`, goldens for light, dark, both high-contrast, 200 % text, a long title, a one-word title; `app/test/perf/shell_perf_test.dart` gains a 40-card case with no art, within budget.

- [ ] **Step 1:** Failing test: a card with `art == null` shows the display title in the recess; the same `emulator/key` always gets the same tint (pin two FNV-1a vectors computed by the formula in D76; the reviewer recomputes them independently); with art the title is not drawn there.
- [ ] **Step 2:** Add the roles and the `[[contrast]]` entry; the brand xtask passes in all four themes.
- [ ] **Step 3:** Implement; the recess title is `ExcludeSemantics` (the card label already names the game).
- [ ] **Step 4:** Goldens; the architect opens every PNG.
- [ ] **Step 5:** `just check` green. Commit; tick.

### Task 3: game page header

**Files:** Create `app/lib/design/components/game_hero.dart`; Modify `app/lib/screens/games/game_detail.dart` (with art, the header replaces the title row and holds Play and **Change image**; without art, nothing changes); Test: `app/test/design/components/game_hero_test.dart`, `app/test/screens/games/game_detail_test.dart`, goldens (wide and narrow, horizontal art, vertical art, no art, high contrast, 200 % text). Reuses existing strings (`artChange`, the play label); adds none.

- [x] **Step 1:** Failing tests: with art the header shows the image, title (`Semantics(header: true)`), emulator mark, Play and Change image; without art the page is unchanged; high contrast shows no image; a broken file falls back to no banner.
- [x] **Step 2:** Implement `GameHero` per D75 (`Image.file` with quantised `cacheWidth`, `gaplessPlayback`, error builder, fade skipped under reduced motion). The image shape is detected in `initState`/`didUpdateWidget`, never during layout, as `GameCard` does.
- [x] **Step 3:** A contrast test: `onSurface` over the scrim's value behind the title, composited over a pure white and a pure black image, reaches 4.5:1 in light and dark.
- [x] **Step 4:** Goldens; the architect opens every PNG. Perf: opening game detail with art stays within budget.
- [x] **Step 5:** `just check` green. Commit; tick.

### Task 4: sort key and CLI search

**Files:** Modify `crates/engine/src/config_keys.rs` (`ui.games.sort`, modelled on `ui.theme` at :48/:110, enum-validated, default `attention`), `crates/cli/src/main.rs` (add `#[arg(long)] search: Option<String>` to `Cmd::Games`, conflicting with its subcommands via `args_conflicts_with_subcommands`; in the `Cmd::Games { cmd: None, .. }` arm call the filter before printing), `crates/cli/src/games_cmd.rs` (`fold(&str) -> String`, `filter(&mut GamesReport, &str)`; `print` shows `games-search-none` when a search left the list empty), `locales/en/lemusync.ftl` and `locales/es/lemusync.ftl` (keys: `games-search-help`, `games-search-none` = "No games match “{ $text }”." / "Ningún juego coincide con “{ $text }”."); Test: config-key tests, CLI tests.

- [ ] **Step 1:** Failing tests: `config set ui.games.sort name` round-trips; `bogus` is a config error with the usual code; `games --search zel` returns only matching games using the folding test vectors from config-and-cli; no match prints `games-search-none` (exit 0); with `--json` it prints `{api_version, games: []}` (the `GamesReport` shape) and no `games-search-none` line; `games alias … --search x` is rejected by clap.
- [ ] **Step 2:** Implement. The folding function is one small pure function documented against the spec table.
- [ ] **Step 3:** `cargo xtask i18n-check` and `just check` green. Commit; tick.

### Task 5: Games screen search and sort

**Files:** Create `app/lib/screens/games/games_toolbar.dart` and `app/lib/screens/games/games_view.dart`; Modify `app/lib/screens/games/games_screen.dart`, `app/lib/screens/games/game_grid.dart` (takes the ordered list), `app/lib/l10n/app_en.arb` and `app_es.arb`; Test: `app/test/screens/games/games_view_test.dart`, `games_screen_test.dart`, goldens (toolbar wide and narrow, an empty search result), `app/test/perf/shell_perf_test.dart`.

**Interfaces:** display name = `gameTitle(game.name, game.key)`; `List<GameEntry> gamesView(List<GameEntry> games, {required String query, required GamesSort sort, required LsStatus Function(GameEntry) statusOf})`, pure; `GamesSort { attention, name, synced }` with the config strings.

**Arb keys (en / es):** `gamesSearchHint` "Search games" / "Buscar juegos"; `gamesSortLabel` "Sort" / "Ordenar"; `gamesSortAttention` "Needs attention first" / "Primero los que requieren atención"; `gamesSortName` "Name" / "Nombre"; `gamesSortSynced` "Last synced" / "Última sincronización"; `gamesSearchNone` "No games match “{query}”" / "Ningún juego coincide con “{query}”"; `gamesSearchClear` "Clear search" / "Borrar búsqueda"; `gamesSortSaveError` "Couldn't save the sort order." / "No se pudo guardar el orden.". `@gamesSearchNone` declares `placeholders.query` (String).

- [ ] **Step 1:** Failing unit tests for `gamesView`: the folding test vectors from config-and-cli, each sort order from D77, ties, never-synced last.
- [ ] **Step 2:** Implement the view, then the toolbar: a search field and a sort menu, both `LsSize.target` tall with labels. On desktop `Ctrl/Cmd+F` focuses search and Esc in the field clears it. An empty result shows `gamesSearchNone` with **Clear search**.
- [ ] **Step 3:** Read `ui.games.sort` on open and on resume, write it on change (pattern: `app/lib/screens/settings/language_controller.dart`). An unknown value means `attention`. A write failure shows `gamesSortSaveError` quietly and keeps the chosen order for the session. The order is recomputed only on open, resume, sort change, search change and a change in the set of game ids (D77); a test in `games_screen_test.dart` shows a status change does not reorder and a new game does.
- [ ] **Step 4:** Goldens; the architect opens every PNG. The perf test adds typing five characters and one sort change.
- [ ] **Step 5:** `cargo xtask i18n-check` and `just check` green. Commit; tick.

### Task 6: closure

- [ ] **Step 1:** Specs: Status Implemented and Code paths current (game-art, design-system, navigation, config-and-cli); CHANGELOG `[Unreleased]` → Added.
- [ ] **Step 2:** Delete this plan and its board row. PR, green CI on all OSes, merge, `just install-local`, read-only check of the Games screen and `lemusync games --search`.
