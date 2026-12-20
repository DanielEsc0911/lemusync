# Library art: game images and emulator icons

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking. Also follow the project skills: `lemusync-feature` (always), `lemusync-docs` (every task), `lemusync-security` (Tasks 1–4, 6, 8: new outbound hosts, parsing downloaded and user-picked images, file writes, IPC), `lemusync-emulator-profile` (Task 2: the profile `[art]` table), `lemusync-ui` (Tasks 5, 7, 8).

**Goal:** Make the library look like a shelf of real cartridges. Each game card shows an image on its label: downloaded art (horizontal first, since the cartridge label is wide), another downloaded image the user picks, or the user's own image. Each card and the game detail show the emulator's icon (Dolphin, Cemu). The feature works the same in the app, the CLI and the config file (P5), on every platform (F1, F3), and ships end to end (F2).

**Architecture:** Same shape as 3d: Flutter → FRB → `crates/bridge/src/link/` → `lemusync_ipc::Client` → `lemusyncd` → `Engine`. But **no download runs on the engine service**, which runs requests one at a time (`crates/engine/src/remote.rs` header). A slow art host must never delay a sync (B3), and IPC frames are capped at 1 MiB (`crates/ipc/src/frame.rs` `MAX_FRAME`), too small for an 8 MiB image. So:
- **The pure part** lives in `core`: which images a game can have, their URLs, the URL allowlist, and the image header check.
- **The service answers one fast request, `ArtPlan`.** For one game or every catalog game, it returns the download setting, the art root and each game's candidates with their URLs, plus what's cached. No network, no writes.
- **The caller does the network and file work.** That's the CLI process, or the app's bridge (on Android the app is the host). It calls `lemusync_engine::art` library functions that take the art root and a plan: download the missing candidates into `<data_dir>/art/cache/…` (atomic writes, so two callers can't corrupt a file), or import a user-picked file into `<data_dir>/art/custom/…`. The app reads the file it picked itself, so a portal or content URI path is never handed to another process.
- **The choice is a plain config key** (`art.choice.<emulator>.<game>`) written through the existing `Config` request (P5).
- **`GameInfo` gains `art: Option<String>`.** It's the local file to show, filled by the service from the cache with `stat` calls only. A games listing never waits on the network.

Emulator icons are bundled app assets with their license texts.

**Tech Stack:** Rust 1.99.0, FRB 2.13.0, Flutter 3.47.6. `reqwest` (workspace, rustls) becomes a direct dependency of `engine` (external crates are outside `cargo xtask layers`); the client comes from `lemusync_store::http` (rustls ring provider + platform verifier, `crates/store/src/http.rs`), never a second TLS setup. No other new crate (percent-encoding is hand-written). No new Dart package (`file_selector` 1.0.4 is already used).

**Spec:** [ui/game-art](../../specs/ui/game-art.md), [security](../../specs/security.md) §Network, §File-system confinement, §Privacy; [config-and-cli](../../specs/config-and-cli.md) §Config file, §Commands; [emulator-profiles](../../specs/emulator-profiles.md) §Schema, §Game discovery; [design-system](../../specs/ui/design-system.md) §Components, §Performance; [i18n](../../specs/i18n.md) §Terminology. Read only the sections a task names.

## Research (2026-12-20, checked with live requests)

| Source | What | Keyed by | Shape |
|---|---|---|---|
| libretro-thumbnails, `raw.githubusercontent.com/libretro-thumbnails/<system>/master/<kind>/<name>.png`, systems `Nintendo_-_GameCube`, `Nintendo_-_Wii`, `Nintendo_-_Wii_U` | `Named_Titles` (title screen), `Named_Snaps` (in-game screenshot), `Named_Boxarts` (box front) | No-Intro/Redump name, the same as a well-named ROM file's stem: `Legend of Zelda, The - Twilight Princess (USA)`. libretro replaces `&*/:\`<>?\|"` in names with `_` | Titles and snaps 512×384 (horizontal, 4:3); boxarts vertical. 404 when missing. Wii U has boxarts for BotW and Bayonetta 2 |
| GameTDB, `art.gametdb.com/<platform>/<kind>/<region>/<id>.<ext>`, platform `wii` (GameCube and Wii) or `wiiu` | `coverfullHQ` (front, spine and back: horizontal), `coverHQ`/`cover` (front, vertical) | Disc ID: GameCube/Wii = the 4-char game code + 2-char maker (`GZ2E01`); Wii U = the product code's last 4 chars + maker (`ALZE01`). Region from the 4th char: `E`→`US`, `J`→`JA`, `P`→`EN`, else `EN` | `wii/coverfullHQ` PNG 1024×680 (1.4 MB); `wiiu/coverfullHQ` JPEG 1632×1080 (0.8 MB); `wii/cover` 160×224 |
| SteamGridDB | Wide "grids" 920×430 | Needs each user's API key | Not used now (P1, P2: no account). Open question in the spec |

What our games already carry: a Dolphin key `01-gz2e` gives `GZ2E` + maker `01`. A Cemu game has its save's `meta.xml` with `product_code` `WUP-P-ALZE` and `company_code` (`0001` → maker `01`); nothing reads `company_code` yet (Task 3 adds it). A Wii U game found only by its disc image has a product code but no company code: maker `01` is assumed, and a wrong guess is just a 404. The Dolphin profile is GameCube only (`profiles/dolphin.toml`); Wii is out of scope. The file path's stem is the libretro name when the ROM is named the No-Intro/Redump way, which is the case for all four of the maintainer's games.

Emulator icons: Cemu `src/resource/logo_icon.png` at tag `v2.6` (MPL-2.0, the same license as LemuSync). Dolphin `Data/dolphin-emu.png` (or `.svg` rasterized) from `dolphin-emu/dolphin` master. Dolphin's `COPYING` says most of the repo is GPL-2.0-or-later. The icon's own license is unconfirmed, so it goes under Verify V-ART-1.


## Decisions for the maintainer (Task 1 records them)

Proposed defaults, applied unless the maintainer says otherwise:

1. **D71 Game art comes from GameTDB and libretro-thumbnails, downloaded only after the user agrees (2026-12-20).**
   - **Why opt-in.** These are the first outbound hosts that aren't the user's storage, and they see the device's IP and which games it has.
   - **The setting.** `art.download` is a local config key: unset means ask, then `true` or `false`. The Games screen asks once with an inline banner ("Show game art? It's downloaded from GameTDB and libretro-thumbnails. They see which games you have." Turn on / Not now), and the answer is saved either way. Settings → Advanced has the same switch.
   - **Hosts.** Downloads run in the calling process (CLI or app), never on the engine service. URLs must start with exactly `https://art.gametdb.com/` or `https://raw.githubusercontent.com/libretro-thumbnails/`. A URL is refused if it has `@`, `\`, `?`, `#`, a port, a `..` segment or `%2e`/`%2E` in the path. Redirects are allowed only to URLs that pass the same check, at most 3 hops.
   - **Requests.** HTTPS only, rustls, a generic `lemusync/<version>` user agent (the store client's) with nothing about the user.
   - **Profiles** name a libretro system and a GameTDB platform as validated identifiers (`[A-Za-z0-9_-]{1,64}`), never a URL (B2).
   - **Rejected:** SteamGridDB (needs a per-user key, P2); a tree listing on `api.github.com` (60 requests per hour, P1); downloads on the engine service (it runs requests one at a time, so a slow host would delay syncs, B3); fetching in Dart (no CLI parity, P5; network rules live in Rust).
2. **D72 Art is local to each device, in `<data_dir>/art/` (2026-12-20).**
   - **Downloads** go to `art/cache/<emulator>/<game>/<candidate id>.<ext>`.
   - **Misses.** A `.miss` marker is written only for a 404, or a 200 that fails the image check or the size cap, and is retried after 7 days. Network errors and timeouts write nothing, so they're retried on the next fetch.
   - **Custom images** go to `art/custom/<emulator>/<game>.<ext>`.
   - **The choice** is the config key `art.choice.<emulator>.<game>` = `"<candidate id>"` or `"custom"` (unset = automatic), parsed like `names.<emulator>.<game>` (`crates/engine/src/config_keys.rs` `parse_name_key`), stored as the TOML table `[art.choice.<emulator>]`.
   - **Path safety.** `emulator` must be a bundled profile id and `game` must pass `games::valid_key` before any path join. Every write goes through `fsx::ensure_no_symlinks(art_root, path)` and then `fsx::write_atomic`.
   - **Not synced.** Art is cosmetic, and syncing it would put images into the user's storage and the repo format (P1). Open question in the spec.
   - **Turning downloads off** stops new downloads; cached and custom images still show. Clearing the cache is deleting `<data_dir>/art/cache` (stated in the spec; no command, P1).
3. **D73 Image limits (2026-12-20).**
   - **Accepted** for downloads and uploads: PNG, JPEG or WebP, sniffed from the magic bytes (the extension and `Content-Type` are ignored), at most 8 MiB, with header-declared dimensions of at most 4096×4096 px. Animated PNGs (an `acTL` chunk before `IDAT`) and animated WebPs (the VP8X animation flag) are refused, so cards never animate (F2).
   - **No decoding in Rust.** The app decodes with `cacheWidth`, so memory follows the display size, whatever the declared size.
   - **Recommended in the UI, not enforced:** 1280×720 (16:9) or larger, under 2 MB. Other shapes are cropped to fit the label; vertical images are shown whole.
   - **Custom import.** The file is opened once without following symlinks: on Unix `O_NOFOLLOW` through `OpenOptionsExt::custom_flags`, on Windows `symlink_metadata` with a reparse-point check first, accepting the narrow race. Then `is_file` is checked on the open handle's metadata, and the read goes through `take(MAX_BYTES + 1)`.
4. **D74 Emulator icons are bundled app assets (2026-12-20).**
   - **Assets.** `app/assets/emulators/<profile id>.png`, one 256 px PNG each, decoded at display size. Each icon's license text is in `app/assets/licenses/` and on the license page.
   - **Fallback.** An emulator without an icon gets the Lucide gamepad.
   - **Scope.** The icons only identify the emulator (nominative use). Console logos aren't shipped (trademarks); the spec lists them under Open questions.
5. **Automatic order.**
   - **Kinds.** The first available of: libretro `Named_Titles` → libretro `Named_Snaps` → libretro `Named_Boxarts` → GameTDB `coverHQ`. GameTDB `coverfullHQ` (back, spine and front) crops badly into a 2:1 label, so it's offered in the picker only, never chosen automatically.
   - **Names** for libretro, tried in order, at most three per kind: the file stem as is; the stem without a trailing `(Rev N)`, `(vN.N)` or `(Disc N)`; the stem without any parenthesised part + ` (USA)` when the ID's region letter is `E`.
   - **No path.** A Cemu game known only from its save gets GameTDB only.

## Global constraints

- **3d's constraints still hold:** tokens only, no `Platform.isX` visuals, semantics, reduced motion, 200 % text, goldens on Linux with `pump()`, open every new or changed PNG, the fake link in every Dart test, Rust tests against a real `lemusync_ipc::Server` and temp dirs, never the maintainer's socket, config or data; W5 trailer only.
- **No real network in tests.** The fetcher sits behind a small async trait (`ArtFetcher`). Tests use a fake that serves fixture bytes per URL and counts calls. One `#[ignore]` test hits the real hosts; Task 9 runs it once.
- **Art never touches the service's time or the sync path.**
  - The service only answers `ArtPlan` and fills `GameInfo.art`, by `stat` in this order: the chosen candidate or custom file, then candidates in automatic order, each of the three extensions.
  - `games_report` never creates a directory and never calls the fetcher.
  - No art code in scan, sync or watch.
  - Every art error is a value with a code (`art_download_off`, `art_not_found`, `art_too_large`, `art_bad_image`, `art_network`, `art_bad_game`) and a localized text.
- **Bounded work.**
  - At most 2 downloads at a time (`tokio::sync::Semaphore`).
  - A 10 s connect timeout and a 30 s total per image.
  - The body is streamed with a running 8 MiB cap: abort past it, never buffer more.
  - Async only; never `reqwest::blocking`.
- **F2.**
  - Card images use `Image.file` with `cacheWidth` set to the logical width × device pixel ratio, `gaplessPlayback`, and an `errorBuilder` that shows the placeholder.
  - The fade-in uses the motion tokens and is skipped under reduced motion.
  - Card heights in a grid stay equal with or without art, because the label always reserves the image area.
- **P6.** Every string goes in `app_en.arb` (with `@description`) and `app_es.arb`, in neutral Latin American Spanish with "tú". CLI output goes through the CLI's i18n.
- **Agents never edit `docs/progress/README.md`**, which the orchestrator updates. Each agent ticks only its own task's boxes.
- **Each task ends** with `just check` green (plus `cd app && flutter test` for app tasks), then its commit with this plan's boxes ticked.

## Order and parallel groups

Task 1 is the gate. Then:

- **Wave A (parallel):** Task 2 (core, profiles) and Task 5 (emulator icons, app only), which touch disjoint files.
- **Wave B:** Task 3 (engine; needs 2).
- **Wave C:** Task 4 (protocol + CLI; needs 3).
- **Wave D:** Task 6 (bridge + Dart link; needs 4 and 5 merged).
- **Wave E, in sequence:** Task 7 (card, grid, opt-in, Settings switch; needs 5 and 6), then Task 8 (picker, upload; needs 7). Both edit `game_detail.dart`, the `.arb` files and the gallery, so Task 8 branches after Task 7 is merged.
- **Task 9** is the orchestrator's: goldens checked by eye, the spec's As built, CHANGELOG, PR, merge, local install.

Each task gets one builder (Sonnet, low effort) in its own worktree, branched from the feature branch after the tasks it needs are merged. Then a ruthless reviewer (Sonnet, low effort, read-only, own worktree) checks it. A fixer runs only if the review has blocking findings. No agent gets more than one task.

## File map

| Path | Responsibility | Task |
|---|---|---|
| `docs/specs/ui/game-art.md` (new), `docs/index.md`, `docs/decisions.md` (D71–D74), `docs/specs/security.md`, `config-and-cli.md`, `emulator-profiles.md`, `ui/design-system.md`, `i18n.md`, `docs/glossary.md` | Specs and decisions | 1 |
| `crates/core/src/art.rs` (new), `crates/core/src/image_sniff.rs` (new), `crates/core/src/profile.rs`, `profiles/dolphin.toml`, `profiles/cemu.toml` | Candidates, URLs, allowlist, image header check, profile `[art]` | 2 |
| `crates/engine/src/art.rs` (new: plan, `art_path_for`, cache listing, custom import), `crates/engine/src/art_fetch.rs` (new: `ArtFetcher`, reqwest fetcher, `fetch_plan`), `crates/engine/src/games.rs` (`company_code`, product code and file stem on the catalog entry; `GameInfo.art`), `config_keys.rs`, `local_config.rs`, `crates/engine/Cargo.toml`, `crates/store/src/http.rs` (a builder variant) | Engine art | 3 |
| `crates/api/src/wire.rs`, `crates/api/src/lib.rs`, `crates/engine/src/remote.rs`, `crates/cli/src/art_cmd.rs` (new), `crates/cli/src/main.rs`, CLI i18n | `ArtPlan`; `lemusync art` | 4 |
| `app/assets/emulators/`, `app/assets/licenses/`, `app/pubspec.yaml`, `app/lib/design/licenses.dart`, `app/lib/design/components/emulator_mark.dart` (new), `design.dart`, `icons.dart`, `game_card.dart`, `app/lib/screens/games/game_detail.dart`, gallery | Emulator icons | 5 |
| `crates/bridge/src/link/art.rs` (new), `model.rs`, `mod.rs`, `fake.rs`, the FRB API file, generated bindings, `app/lib/app/daemon_link.dart`, `app/test/support/fake_link.dart` | Bridge calls, Dart link, fake | 6 |
| `game_card.dart`, `game_grid.dart`, `games_screen.dart`, `app/lib/screens/settings/advanced_page.dart` (+ controller), gallery, `.arb` | Card art, placeholder, opt-in banner, switch | 7 |
| `app/lib/screens/games/art_picker.dart` (new), `game_detail.dart`, `.arb` | Picker, upload, automatic | 8 |

---

### Task 1: specs and decisions (gate)

**Files:**
- Create `docs/specs/ui/game-art.md`.
- Modify `docs/index.md`: an Interfaces row, and the "UI screen or component" reading path.
- Modify `docs/decisions.md`: D71–D74 from this plan, copied faithfully, each with Why and Rejected.
- Modify `docs/specs/security.md`:
  - §Network: the art allowlist as the one exception to "outbound only to configured backends", run by the CLI or app process, linking D71.
  - §File-system confinement: writes only under `<data_dir>/art/`, and the custom import recipe.
  - §Privacy: what the art hosts see.
- Modify `docs/specs/config-and-cli.md`: keys `art.download` and `art.choice.<emulator>.<game>`; commands `lemusync art list|set|fetch`; request `art_plan`; error codes `art_*`.
- Modify `docs/specs/emulator-profiles.md` §Schema: an optional `[art]` with `libretro_system` and `gametdb_platform`.
- Modify `docs/specs/ui/design-system.md` §Components: the card's image area and `EmulatorMark`.
- Modify `docs/glossary.md`: art, candidate, automatic art.
- Modify `docs/specs/i18n.md` §Terminology: art = "imagen del juego", custom image = "imagen propia".

- [x] **Step 1:** Write `game-art.md` with Status Decided and these sections:
  - Purpose.
  - Sources: the Research table.
  - Candidates and the automatic order.
  - Who downloads: the caller, never the service, and why.
  - Cache layout and misses.
  - Choice and custom images.
  - Limits and recommendations.
  - Requests and CLI.
  - UI: a 2:1 card image area inside the label recess; vertical images contained; the placeholder is the emulator mark on the sunken surface; the opt-in banner; the picker.
  - Edge cases: no path; an ID without a known region letter; offline; downloads turned off after being on; two callers fetching at once; a wrong maker guess for a disc-only Wii U game.
  - Verify:
    - V-ART-1: the Dolphin icon's license.
    - V-ART-2: the app and the daemon resolve the same `<data_dir>` under Flatpak and on Android.
    - V-ART-3: GameTDB and libretro accept the generic user agent without throttling.
  - Open questions: SteamGridDB with a user key, syncing custom art, console marks, Wii.
- [x] **Step 2:** Make the other spec edits and add the decisions above. Link the spec both ways.
- [x] **Step 3:** `cargo xtask docs-check` and `just check` green; commit `docs(art): game art and emulator icon specs, D71–D74`.

### Task 2: core candidates, URL allowlist, image check, profile `[art]`

**Files:**
- Create `crates/core/src/art.rs` and `crates/core/src/image_sniff.rs`.
- Modify `crates/core/src/lib.rs`.
- Modify `crates/core/src/profile.rs`: an optional `art: Option<ArtSpec>` with `libretro_system` and `gametdb_platform`, validated in the existing profile validation.
- Modify `profiles/dolphin.toml`: `[art] libretro_system = "Nintendo_-_GameCube"`, `gametdb_platform = "wii"`.
- Modify `profiles/cemu.toml`: `libretro_system = "Nintendo_-_Wii_U"`, `gametdb_platform = "wiiu"`.

Pure: no I/O, no async, no new crate.

**Interfaces (produced):**
- **Disc IDs:**
  - `pub fn gametdb_id_from_gc_key(key: &str) -> Option<String>`: `01-gz2e` → `GZ2E01`.
  - `pub fn gametdb_id_from_wiiu(product_code: &str, company_code: Option<&str>) -> Option<String>`: `WUP-P-ALZE` + `Some("0001")` → `ALZE01`; `None` → maker `01`.
  - `pub fn gametdb_region(id: &str) -> &'static str`: 4th char `E`→`US`, `J`→`JA`, `P`→`EN`, anything else → `EN`.
- **Candidates:**
  - `pub struct ArtInput<'a> { art: &'a ArtSpec, disc_id: Option<&'a str>, file_stem: Option<&'a str> }`.
  - `pub enum Orientation { Horizontal, Vertical }`.
  - `pub struct Candidate { id: &'static str, orientation: Orientation, automatic: bool, urls: Vec<String> }`, where `id` is one of `libretro-title`, `libretro-snap`, `libretro-boxart`, `gametdb-cover`, `gametdb-coverfull`.
  - `pub fn candidates(input: &ArtInput) -> Vec<Candidate>`: the automatic ones first, in D71 item 5 order, then `gametdb-coverfull` with `automatic: false`.
  - Name parts are libretro-sanitized (`&*/:\`<>?|"` → `_`), then percent-encoded by a hand-written path-segment encoder (everything outside `A-Za-z0-9-._~` → `%XX`).
- **Allowlist:** `pub fn url_allowed(url: &str) -> bool`, hand-parsed to the D71 rule.
- **Image check:**
  - `pub enum ImageFormat { Png, Jpeg, Webp }`.
  - `pub struct ImageInfo { format: ImageFormat, width: u32, height: u32 }`.
  - `pub fn sniff(bytes: &[u8]) -> Result<ImageInfo, ImageError>`, which reads only headers: PNG IHDR plus a chunk walk up to `IDAT` to refuse `acTL`; JPEG walks markers to the first SOFn; WebP reads VP8, VP8L or VP8X and refuses the animation flag.
  - Consts `MAX_BYTES = 8 * 1024 * 1024`, `MAX_SIDE = 4096`.
  - `pub fn extension(ImageFormat) -> &'static str`: `png`, `jpg` or `webp`.

- [x] **Step 1:** Failing tests:
  - **Disc IDs:** the ID functions (good, bad and short input) and `gametdb_region` for `E`, `J`, `P` and `D`.
  - **Candidates for the maintainer's four games:**
    - Twilight Princess, `01-gz2e` and stem `Legend of Zelda, The - Twilight Princess (USA)`: the title URL equals `https://raw.githubusercontent.com/libretro-thumbnails/Nintendo_-_GameCube/master/Named_Titles/Legend%20of%20Zelda%2C%20The%20-%20Twilight%20Princess%20%28USA%29.png`.
    - BotW, `ALZE01` with its stem.
    - MK8, stem `Mario Kart 8 (USA) (En,Fr,Es) (Rev 5)`: the second name drops `(Rev 5)`.
    - A Cemu game without a path: GameTDB only.
  - **Sanitizing:** `A: B?` → `A_ B_`.
  - **Allowlist:** every candidate URL passes `url_allowed`. It refuses `http://…`, another host, `https://raw.githubusercontent.com/evil/…`, `https://raw.githubusercontent.com/libretro-thumbnails/../evil`, `%2e%2e`, `https://art.gametdb.com@evil.com/`, `https://art.gametdb.com:444/`, `?` and `#`.
  - **Image check:** `sniff` accepts tiny real PNG, JPEG and WebP fixtures, generated once and committed under `crates/core/src/golden/art/`, each under 1 KiB. It refuses truncated input, wrong magic, a 4097 px side, an APNG and an animated WebP. A deterministic fuzz loop (20k inputs, no new dependency) replaces the proptest and checks that `sniff` never panics.
  - **Profile validation:** `gametdb_platform = "../x"` or a URL fails.
- [x] **Step 2:** Run; they fail.
- [x] **Step 3:** Implement. One responsibility per file (B1).
- [x] **Step 4:** Tests green; `cargo xtask layers` green.
- [x] **Step 5:** `just check`; commit `feat(core): art candidates, URL allowlist, image header check, profile [art]`; tick.

### Task 3: engine art

**Files:**
- Create `crates/engine/src/art.rs`: the plan, `art_path_for`, the cache listing and the custom import.
- Create `crates/engine/src/art_fetch.rs`: `ArtFetcher` and its reqwest implementation, and `fetch_plan`.
- Modify `crates/engine/src/lib.rs` (exports) and `crates/engine/Cargo.toml` (`reqwest` workspace dep and `tokio` `sync` if missing).
- Modify `crates/store/src/http.rs`: add `pub fn http_client_builder() -> Result<reqwest::ClientBuilder, StoreError>` holding today's TLS, https-only and user-agent setup; `http_client()` builds from it, with no change in behaviour.
- Modify `crates/engine/src/games.rs`:
  - Read `company_code` next to `product_code` wherever the save or title `meta.xml` is parsed; grep `product_code` in `games.rs` and extend that parser.
  - Carry `product_code`, `company_code` and the file stem of `path` on the catalog `GameEntry`, as private engine fields, not on the wire.
  - Fill `GameInfo.art` with `art_path_for`. Task 3 adds the field in `crates/api/src/lib.rs` (`art: Option<String>`, `#[serde(default, skip_serializing_if = "Option::is_none")]`), with a wire test that an old `GameInfo` without `art` still deserializes.
- Modify `crates/engine/src/config_keys.rs` and `local_config.rs`: `art.download` as a bool in the fixed match (unset = ask), and `art.choice.<emulator>.<game>` parsed like `parse_name_key`, its value validated against the candidate ids plus `custom`.

**Interfaces (produced):**
- **The plan, on the service, fast:**
  - `Engine::art_plan(game: Option<(String, String)>) -> Result<ArtPlan, EngineError>`, where the pair is (emulator, key).
  - `ArtPlan { download: Option<bool>, root: PathBuf /* <data_dir>/art */, games: Vec<ArtGamePlan { emulator, key, choice: Option<String>, candidates: Vec<core::art::Candidate> }> }`.
  - No network, no writes. Unknown emulator or game → `art_bad_game`.
- **Library functions, run by the caller:**
  - `pub async fn fetch_plan(plan: &ArtPlan, fetcher: &dyn ArtFetcher, mode: FetchMode::{AutomaticOnly, All}) -> ArtFetchReport { fetched, missing, failed }`.
    - Refuses with `art_download_off` unless `plan.download == Some(true)`.
    - `AutomaticOnly` tries a game's automatic candidates in order and stops at the first cached or fetched one. `All` tries every candidate of every game in the plan (the picker's use).
    - Candidates with a cached file or a fresh `.miss` are skipped.
    - Bytes pass `sniff` before `write_atomic`; `.miss` is written only per D72.
  - `pub fn listing(root, game_plan) -> ArtListing { selected: Option<String>, items: Vec<ArtItem { id, orientation, width, height, path }> }`: cached candidates plus `custom` when present, horizontal first. Width and height come from `sniff` on the cached file.
  - `pub fn import_custom(root, emulator, key, src: &Path) -> Result<PathBuf, EngineError>`: the D73 recipe. It writes `custom/<emulator>/<game>.<ext>` and removes an older custom file with another extension. It doesn't touch config; the caller then sets `art.choice…` = `custom` through config.
  - `pub fn art_path_for(root, emulator, key, choice) -> Option<PathBuf>`, in the stat order of the Global constraints.
  - `ArtFetcher`: `async fn get(&self, url: &str) -> Result<Option<Vec<u8>>, ArtError>`, where `None` is a 404. The reqwest implementation uses `http_client_builder()` plus `redirect::Policy::custom`, which re-checks `url_allowed` and stops after 3 hops, a 10 s connect timeout, a 30 s total timeout and the streamed 8 MiB cap. `fetch_plan` holds a 2-permit semaphore.

- [x] **Step 1:** Failing tests, all with a temp `data_dir` and a fake `ArtFetcher`:
  - **The download setting:** `fetch_plan` refuses while download is unset or false.
  - **The first hit wins:** with download on, the first available automatic candidate is cached, and `games_report` then shows it in `GameInfo.art`.
  - **Misses:** a 404 for every candidate writes `.miss` markers, and a second call within 7 days makes no request (the fake counts calls). A network error writes nothing, and a second call retries.
  - **Bad bytes:** a body over 8 MiB, or with bad magic, isn't written.
  - **Custom import:** a symlink, a directory, a 9 MiB file or a text file is refused with the right code. A valid PNG is imported and wins `art_path_for` when the choice is `custom`.
  - **Bad games:** `art_plan` with emulator `nope` or key `../x` or `a/b` → `art_bad_game`, with no path touched.
  - **Config:** `art.choice.cemu.101c9400` round-trips through `config set/get/unset`; a value `bogus` is refused.
  - **No side effects in listings:** `games_report` makes zero fetcher calls and creates no directory.
  - **The real client:** the redirect policy refuses a hop to a host off the list. Unit-test the policy function.
- [x] **Step 2:** Run; fail.
- [x] **Step 3:** Implement. No art call from scan, sync or watch.
- [x] **Step 4:** Tests green; the engine and reliability suites stay green; `cargo xtask layers` green.
- [x] **Step 5:** `just check`; commit `feat(engine): game art plan, cache, downloads and custom images`; tick.

### Task 4: protocol and CLI

**Files:**
- Modify `crates/api/src/lib.rs`: `ArtPlanReport { api_version, download: Option<bool>, root: String, games: [{ emulator, key, choice, candidates: [{ id, orientation, automatic, urls }] }] }`, with a `--json` doc example.
- Modify `crates/api/src/wire.rs`: `Request::ArtPlan { emulator: Option<String>, key: Option<String> }` and `Response::ArtPlan(ArtPlanReport)`, with golden JSON tests like the existing ones.
- Modify `crates/engine/src/remote.rs`: dispatch to `Engine::art_plan`, and conversions between the engine and wire types.
- Create `crates/cli/src/art_cmd.rs`, where `<game>` resolves like `play`'s game references:
  - `lemusync art list <game> [--json]`: plan for one game; if download is on, `fetch_plan(All)`; then print the listing.
  - `lemusync art set <game> (--auto | --candidate <id> | --file <path>)`: `--file` runs `import_custom` and then config set; `--candidate` checks the candidate is cached and then config set; `--auto` runs config unset.
  - `lemusync art fetch [--json]`: plan for every game, then `fetch_plan(AutomaticOnly)`.
  - With download unset or false, `list` prints what's cached plus the localized `art_download_off` hint, and `fetch` fails with it.
- Modify `crates/cli/src/main.rs` (parser and help) and the CLI's en/es strings.

- [x] **Step 1:** Failing tests:
  - Wire goldens for the request and response.
  - CLI tests against a temp config and data dir with a fake fetcher, or files put in the cache by hand: `art list --json`, `art set --file`, `art set --auto`, and `art fetch` refused while download is unset.
- [x] **Step 2:** Run; fail.
- [x] **Step 3:** Implement. Human output is one line per item: id, orientation, size in px, and `*` on the one shown.
- [x] **Step 4:** Tests green.
- [x] **Step 5:** `just check`; commit `feat(cli): lemusync art list, set and fetch`; tick. As built: fill **Code:** in `game-art.md` for Tasks 2–4.

### Task 5: emulator icons

**Files:**
- **Create the icons**, `app/assets/emulators/dolphin.png` and `cemu.png`, 256×256 PNG each:
  - Dolphin: `Data/dolphin-emu.png` from `dolphin-emu/dolphin` master; rasterize `Data/dolphin-emu.svg` at 256 px if the PNG is smaller.
  - Cemu: `src/resource/logo_icon.png` at tag `v2.6`, resized to 256 px.
  - Download into a fresh empty temp dir, check with `file`, convert with ImageMagick (`magick`) or `rsvg-convert`, then copy into the repo.
- **Create the license texts:**
  - `app/assets/licenses/dolphin-GPL-2.0-or-later.txt`, from Dolphin's `LICENSES/GPL-2.0-or-later.txt`.
  - `app/assets/licenses/cemu-MPL-2.0.txt`, from Cemu's `LICENSE.txt`.
- **Create `app/lib/design/components/emulator_mark.dart`:** `EmulatorMark({required String emulator, required double size})`. For a known profile id it shows the asset with `cacheWidth` = size × DPR; otherwise the gamepad icon. Wrap it in `ExcludeSemantics`, since the emulator name is always in the text beside it.
- **Modify:**
  - `app/pubspec.yaml` (assets).
  - `app/lib/design/licenses.dart` (two entries).
  - `app/lib/design/design.dart` (export).
  - `app/lib/design/icons.dart` (a gamepad icon if none exists).
  - `game_card.dart`: the mark at `LsSize.iconSm` before the emulator caption, in a `Row`.
  - `app/lib/screens/games/game_detail.dart`: the mark at `LsSize.iconMd` beside the emulator name in the header.
  - `app/lib/gallery/component_sections.dart`: an EmulatorMark row.

- [x] **Step 1:** Failing widget tests: `EmulatorMark(emulator: 'cemu', …)` shows an `Image` from `assets/emulators/cemu.png`; an unknown id shows the gamepad icon; the license registry lists Dolphin and Cemu; the card's semantics label is unchanged.
- [x] **Step 2:** Run; fail.
- [x] **Step 3:** Implement; update the affected goldens and open each changed PNG.
- [x] **Step 4:** `cd app && flutter test` green.
- [x] **Step 5:** `just check`; commit `feat(app): emulator icons on cards and game detail`; tick.

### Task 6: bridge and Dart link

**Files:**
- Create `crates/bridge/src/link/art.rs`, with three calls that run in the app's process, like `link/calls.rs`:
  - `art_plan`: one short connection with the usual timeout.
  - `art_fetch(emulator?, key?, all: bool)`: `art_plan` over IPC, then `fetch_plan` locally with the reqwest fetcher; no IPC timeout around the downloads, which are bounded by their own timeouts.
  - `art_listing(emulator, key)` and `art_import(emulator, key, path)`: local, then `configSet` over IPC.
  - On Android the app is the host, so the same functions run in-process.
- Modify `crates/bridge/src/link/model.rs` (DTOs and `art` on the game DTO), `mod.rs`, `fake.rs`, and the FRB API file the other link calls are exposed from, then regenerate FRB with the repo's command.
- Modify `app/lib/app/daemon_link.dart`: `artFetch`, `artListing`, `artImport`, `artChoose(id?)` (a config set or unset), each returning `CallResult`.
- Modify `app/test/support/fake_link.dart`: scripted responses and a call log.

- [x] **Step 1:** Failing Rust tests against a real `lemusync_ipc::Server` in a temp dir with a fake fetcher, as the existing link tests do. Failing Dart tests that the fake link records the calls and the game model carries `art`.
- [x] **Step 2:** Run; fail.
- [x] **Step 3:** Implement; regenerate the bindings.
- [x] **Step 4:** Tests green.
- [x] **Step 5:** `just check`; commit `feat(bridge): art calls and game art field`; tick.

### Task 7: card art, opt-in and Settings switch

Branch after Tasks 5 and 6 are merged.

**Files:**
- Modify `app/lib/design/components/game_card.dart`:
  - An optional `art` file path.
  - A 2:1 image area at the top of the label recess, with `LsShape.radiusSm`. Use `BoxFit.cover` when the decoded image's width ≥ height, else `BoxFit.contain` on `surfaceSunken`.
  - No art: the placeholder, `EmulatorMark` at `LsSize.iconLg` centred on the sunken surface.
  - The area is always reserved.
- Modify `app/lib/screens/games/game_grid.dart`: pass `game.art`.
- Modify `app/lib/screens/games/games_screen.dart`:
  - On open, if `art.download` is unset, show the opt-in banner above the grid.
  - Turn on → `configSet art.download true`, then `artFetch`, then refetch the games.
  - Not now → `configSet art.download false`.
  - If `true`, call `artFetch` once per screen open and refetch the games when `fetched > 0`.
  - Errors stay quiet; art is cosmetic.
- Modify `app/lib/screens/settings/advanced_page.dart` and its controller: the "Download game art" switch, with one line naming both hosts.
- Modify `app/lib/gallery/component_sections.dart`: cards with horizontal art, vertical art and no art.
- Modify `app_en.arb` and `app_es.arb`; add tests and goldens under `app/test/`.

- [ ] **Step 1:** Failing tests:
  - A card with art shows an `Image` with `cacheWidth` set.
  - A card without art shows the placeholder, and its height equals that of a card with art in the same grid.
  - The banner appears only when `art.download` is unset, and each button writes its value.
  - With download on, opening Games calls `artFetch` once, and refetches when something was fetched.
  - The Settings switch writes `art.download`.
  - Goldens for the three card variants in light and dark, with small fixture images under `app/test/fixtures/art/`.
  - The existing perf test still meets the frame budget with art on every card.
- [ ] **Step 2:** Run; fail.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** `cd app && flutter test` green; open every new or changed golden.
- [ ] **Step 5:** `just check`; commit `feat(app): game art on library cards, opt-in and setting`; tick.

### Task 8: image picker and custom upload

Branch after Task 7 is merged.

**Files:**
- Create `app/lib/screens/games/art_picker.dart`:
  - **Container.** A dialog on wide screens and a bottom sheet on narrow ones, using the same width breakpoint and sheet pattern as `app/lib/screens/flows/play_sheet.dart`. The dialog chrome follows `app/lib/design/components/confirm_dialog.dart`.
  - **Loading.** It calls `artFetch(emulator, key, all: true)`, then `artListing`, with a loading state.
  - **Grid.** Candidates, horizontal first, each with its orientation, its pixel size and a check on the selected one.
  - **Actions.** "Upload image…", "Use automatic" and Cancel.
  - **Upload** uses `file_selector` `openFile` with PNG, JPEG and WebP type groups, then calls `artImport`.
  - **The hint under Upload:** "Recommended: 1280 × 720 (16:9) or larger, PNG, JPEG or WebP, under 2 MB. Up to 8 MB and 4096 px work. Other shapes are cropped to fit."
  - **Errors** are shown by code, localized.
- Modify `app/lib/screens/games/game_detail.dart`: one "Change image" action that opens the picker, and refetches the games when the picker closes with a change.
- Modify `app_en.arb` and `app_es.arb`; add tests and goldens.

- [ ] **Step 1:** Failing tests with the fake link:
  - The picker lists candidates, horizontal first.
  - Choosing one calls `artChoose(id)`.
  - Upload with a fake chooser calls `artImport` with the path.
  - `art_too_large` and `art_bad_image` show their localized text.
  - "Use automatic" calls `artChoose(null)`.
  - With download off, the picker still offers Upload, says downloads are off, and has a link to the setting.
  - Keyboard: the Tab order is right and Esc closes the picker.
  - Each candidate has a semantics label.
  - Goldens: the picker with candidates, empty (download off), and the error state.
- [ ] **Step 2:** Run; fail.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** `cd app && flutter test` green; open every new golden.
- [ ] **Step 5:** `just check`; commit `feat(app): choose or upload a game image`; tick.

### Task 9: finish (orchestrator)

- [ ] **Step 1:** Merge every task branch; `just check` and `cd app && flutter test` green on the merged branch.
- [ ] **Step 2:** Open every golden that changed. Run the `#[ignore]` real-host test once, against temp dirs only.
- [ ] **Step 3:** `game-art.md` Status → Implemented, **Code:** filled; CHANGELOG `[Unreleased]`; delete this plan and its board row.
- [ ] **Step 4:** PR, CI green, merge, `just install-local`.
