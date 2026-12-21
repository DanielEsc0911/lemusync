# Game art

> **Status:** Implemented · **Related:** [rules](../../rules.md) (F1, F2, F3, B2, B3, P1, P2, P5, P6), [decisions](../../decisions.md#d71-game-art-comes-from-gametdb-and-libretro-thumbnails-downloaded-only-after-the-user-agrees-2026-12-20) (D71–D74, D78), [security](../security.md#network), [config-and-cli](../config-and-cli.md#config-file), [emulator-profiles](../emulator-profiles.md#schema-v1), [design-system](design-system.md#components) · **Code:** `crates/core/src/art.rs`, `crates/core/src/image_sniff.rs`, `crates/engine/src/art.rs`, `crates/engine/src/art_fetch.rs`, `crates/engine/src/remote.rs` (`art_plan`, wire conversions), `crates/api/src/lib.rs` (`ArtPlanReport`), `crates/api/src/wire.rs`, `crates/cli/src/art_cmd.rs`, `crates/bridge/src/link/art.rs`, `app/lib/design/components/game_card.dart` (`artTintIndex`), `app/lib/design/components/game_hero.dart`, `app/lib/screens/games/game_detail.dart`, `app/lib/design/components/emulator_mark.dart`, `app/lib/screens/games/art_picker.dart`, `app/lib/screens/games/games_screen.dart`, `app/lib/screens/games/game_manage.dart`, `crates/engine/src/games.rs` (`GameInfo.banner`), `crates/engine/src/config_keys.rs` (`art.banner.*`)

## Purpose
Make the library look like a shelf of cartridges: each game card shows an image on its label, and each card and the game detail show the emulator's icon. The image is downloaded art, another downloaded image the user picks, or the user's own file. Same in the app, the CLI and the config file (P5), on every platform (F1, F3).

## Sources
Checked with live requests on 2026-12-20.

| Source | What | Keyed by | Shape |
|---|---|---|---|
| libretro-thumbnails, `raw.githubusercontent.com/libretro-thumbnails/<system>/master/<kind>/<name>.png`, systems `Nintendo_-_GameCube`, `Nintendo_-_Wii`, `Nintendo_-_Wii_U` | `Named_Titles` (title screen), `Named_Snaps` (in-game screenshot), `Named_Boxarts` (box front) | No-Intro/Redump name, the same as a well-named ROM file's stem: `Legend of Zelda, The - Twilight Princess (USA)`. libretro replaces `&*/:\`<>?\|"` in names with `_` | Titles and snaps 512×384 (horizontal, 4:3); boxarts vertical. 404 when missing. Wii U has boxarts for BotW and Bayonetta 2 |
| GameTDB, `art.gametdb.com/<platform>/<kind>/<region>/<id>.<ext>`, platform `wii` (GameCube and Wii) or `wiiu` | `coverfullHQ` (front, spine and back: horizontal), `coverHQ`/`cover` (front, vertical) | Disc ID: GameCube/Wii = the 4-char game code + 2-char maker (`GZ2E01`); Wii U = the product code's last 4 chars + maker (`ALZE01`). Region from the 4th char: `E`→`US`, `J`→`JA`, `P`→`EN`, else `EN` | `wii/coverfullHQ` PNG 1024×680 (1.4 MB); `wiiu/coverfullHQ` JPEG 1632×1080 (0.8 MB); `wii/cover` 160×224 |
| SteamGridDB | Wide "grids" 920×430 | Needs each user's API key | Not used now (P1, P2: no account). See Open questions |

What our games already carry: a Dolphin key `01-gz2e` gives `GZ2E` + maker `01`. A Cemu game has its save's `meta.xml` with `product_code` `WUP-P-ALZE` and `company_code` (`0001` → maker `01`); the profile's `games.scan.company` names the element, and the catalog keeps both codes and the file stem, engine-internal. A Wii U game found only by its disc image has a product code but no company code: maker `01` is assumed, and a wrong guess is just a 404. The Dolphin profile is GameCube only; Wii is out of scope. The file path's stem is the libretro name when the ROM is named the No-Intro/Redump way.

Profiles name the sources with an optional `[art]` table ([emulator-profiles §Schema](../emulator-profiles.md#schema-v1)); never a URL (B2).

## Candidates and the automatic order
A candidate is one image a game can have: a source, a kind and a URL, with an id. A game's candidates are computed from its key, name, file stem and IDs, with no network.

- **Automatic art** is the first available of: libretro `Named_Titles` → libretro `Named_Snaps` → libretro `Named_Boxarts` → GameTDB `coverHQ`. GameTDB `coverfullHQ` (back, spine and front) crops badly into a 2:1 label, so it is offered in the picker only, never chosen automatically.
- **libretro names**, tried in order, at most three per kind: the file stem as is; the stem without a trailing `(Rev N)`, `(vN.N)` or `(Disc N)`; the stem without any parenthesised part plus ` (USA)` when the ID's region letter is `E`.
- A Cemu game known only from its save has no path, so it gets GameTDB only.

## Who downloads
The caller, never the engine service ([D71](../../decisions.md#d71-game-art-comes-from-gametdb-and-libretro-thumbnails-downloaded-only-after-the-user-agrees-2026-12-20)). The service runs requests one at a time, so a slow art host would delay a sync (B3), and IPC frames are capped at 1 MiB, too small for an 8 MiB image.

- The service answers one fast request, `art_plan`: the download setting, the art root and each game's candidates with URLs, plus what is cached. No network, no writes.
- In code: `Engine::art_plan` (service), then `lemusync_engine::art::{fetch_plan, listing, import_custom, art_path_for}` (caller). `fetch_plan` returns `art_download_off` unless `art.download` is `true`, takes an `ArtFetcher` (the real one is `HttpFetcher`), and runs at most 2 requests at once.
- The CLI process, or the app's bridge (on Android the app is the host), downloads the missing candidates or imports a picked file through `lemusync_engine::art`, taking the art root and a plan. The bridge's root is its own (`Locations::from_os()`, or the hosted engine's `Locations::android` on Android), never the one in the plan; calls `art_fetch`, `art_listing`, `art_import`, `art_choose` return `art_*` codes as `Failed` values, and the game list's `art` path is shown only when it lies inside that root.
- `GameInfo.art` is the local file to show, filled by the service from the cache with `stat` calls only: the chosen candidate or custom file, then candidates in automatic order. A games listing never waits on the network and never creates a directory.

### Network rules
- URLs must start with exactly `https://art.gametdb.com/` or `https://raw.githubusercontent.com/libretro-thumbnails/`.
- Refuse a URL with `@`, `\`, `?`, `#`, a port, a `..` segment or `%2e`/`%2E` in the path.
- Redirects follow only to URLs that pass the same check, at most 3 hops.
- HTTPS only, rustls through the store's client, a generic `lemusync/<version>` user agent with nothing about the user.
- At most 2 downloads at a time, a 10 s connect timeout, 30 s per image, and a streamed 8 MiB cap.

## Cache layout and misses
Art is local to each device, in `<data_dir>/art/` ([D72](../../decisions.md#d72-art-is-local-to-each-device-in-data_dirart-2026-12-20)); it is not synced.

| Path | Holds |
|---|---|
| `art/cache/<emulator>/<game>/<candidate id>.<ext>` | Downloaded images |
| `art/cache/…/<candidate id>.miss` | A miss marker, retried after 7 days. Written only for a 404, or a 200 that fails the image check or the size cap. Network errors and timeouts write nothing |
| `art/custom/<emulator>/<game>.<ext>` | The user's own card image |
| `art/banner/<emulator>/<game>.<ext>` | The user's own banner image ([D78](../../decisions.md#d78-the-game-page-banner-has-its-own-image-separate-from-the-card-2026-12-21)), under the same art root |

`emulator` must be a bundled profile id and `game` must pass the game-key check before any path join. Every write goes through the no-symlink check and an atomic write, so two callers cannot corrupt a file. Turning downloads off stops new downloads; cached and custom images still show. Clearing the cache is deleting `<data_dir>/art/cache` (no command, P1).

## Choice and custom images
The choice is the config key `art.choice.<emulator>.<game>` = `"<candidate id>"` or `"custom"`; unset means automatic ([config-and-cli §Config file](../config-and-cli.md#config-file)). Custom import opens the file once without following symlinks, checks it is a regular file on the open handle, and reads at most the size cap plus one byte ([security §File-system confinement](../security.md#file-system-confinement)). The app reads the picked file itself, so a portal or content URI path is never handed to another process.

**Banner (As built, [D78](../../decisions.md#d78-the-game-page-banner-has-its-own-image-separate-from-the-card-2026-12-21)).** The game page banner has its own image, kept apart from the card's.

## Limits and recommendations
[D73](../../decisions.md#d73-image-limits-2026-12-20).

- **Accepted** for downloads and uploads: PNG, JPEG or WebP, sniffed from the magic bytes (extension and `Content-Type` are ignored), at most 8 MiB, header-declared dimensions at most 4096×4096 px. Animated PNG and animated WebP are refused, so cards never animate (F2).
- **No decoding in Rust.** The app decodes with `cacheWidth`, so memory follows the display size.
- **Recommended in the UI, not enforced:** 1280×720 (16:9) or larger, under 2 MB.

## Requests and CLI
- The `art_plan` request, the `lemusync art` commands, the keys `art.download` and `art.choice.*` and the `art_*` error codes are listed only in [config-and-cli](../config-and-cli.md#commands).
- `art.download` is unset (ask), `true` or `false`, per device.

## UI
- The card's label recess holds a 2:1 image area, always reserved, so card heights stay equal with or without art. Horizontal images are cropped to fill it; vertical images are contained whole.
- **Cards without art ([D76](../../decisions.md#d76-a-card-without-art-shows-its-title-on-one-of-six-tints-2026-12-20)).** With no art the tinted tile covers the 2:1 image area plus the title slot below it (one block, so card heights stay equal) and shows the display title (`LsType.title`, grows with large text instead of clipping, excluded from semantics because the card label names the game) over one of the six `artTint1`–`artTint6` roles with `onArtTint` text. The tint is fixed per game by the FNV-1a formula in D76. The emulator mark stays small in a corner. In both high-contrast themes every tint equals `surfaceSunken`. This replaces the centred-mark placeholder when no art exists; a file that fails to load shows the same tile.
- **Game page header (As built with D78/D79; [D75](../../decisions.md#d75-the-game-page-header-is-a-banner-with-a-scrim-no-blur-2026-12-20)).** With art, game detail opens with a banner holding the title, emulator mark, Play and the game menu ([D79](../../decisions.md#d79-the-game-menu-and-the-short-history-2026-12-21)). The banner shows the banner image (D78), not the card's once the user chose one. High-contrast themes show no image. With no banner (**No banner**, no art or a failed load) the page keeps today's layout, with the menu in the title row. Play in the header follows the no-art title-row rule (only when the game has no save streams); the banner image stays capped and only the text area grows at large text. Sizes, scrim and decoding are in D75. The title is `Semantics(header: true)`.
- The image is `Image.file` with `cacheWidth` set to logical width × device pixel ratio, `gaplessPlayback` and an error builder showing the title-on-tint recess. The fade-in uses the motion tokens and is skipped under reduced motion.
- The image is decorative (`ExcludeSemantics`); the card's label is unchanged.
- The Games screen reads `art.download` when it opens: unset shows the banner, `true` runs `art fetch` once in the background and refetches the games when something was fetched. Errors are quiet.
- The emulator mark (D74): a bundled 256 px PNG per profile id in `app/assets/emulators/`, with its license text in `app/assets/licenses/` and on the license page. An emulator without one gets the Lucide gamepad. Console logos are not shipped.
- The opt-in banner on the Games screen asks once: "Show game art? It's downloaded from GameTDB and libretro-thumbnails. They see which games you have." (Turn on / Not now). The answer is saved either way. Settings → Advanced has the same switch.
- **Picker** (`screens/games/art_picker.dart`, Task 8): (As built, D78/D79: the game menu's **Change banner…** opens the picker for the banner; the app no longer offers the card.) It opens a dialog from 600 dp (`LsSize.breakpointMedium`) and a bottom sheet below, the same steps in both. On open it runs `art_fetch` for the game with `all` (a failure with `art_download_off` is a note, not an error), then `art_listing`, with a loading state.
- (As built, D78/D79) In banner mode the picker has a **No banner** option (`art.banner` = `none`) beside the automatic option, which unsets the key so the banner follows the card; there it reads "Same as card". An unknown hand-edited `art.banner` value follows the card. Config-write errors reach the app as code `usage` with a `reason:detail` message (`config_unknown_key` from an older daemon among them), which the picker localizes.
- Candidates are a grid, horizontal first as the listing orders them. Each tile has a thumbnail (`Image.file` with `cacheWidth`; horizontal cropped, vertical contained), its orientation, `W × H px` and a check when selected. A tile is a button with a semantics label (orientation, size, selected) and at least `LsSize.target` tall. Tapping one calls `art_choose(id)`.
- **Upload image…** opens `file_selector` `openFile` (PNG, JPEG, WebP) behind an injectable chooser, then `art_import(path)`. **Use automatic** calls `art_choose(None)`. Cancel and Esc close with no change. A successful choose, import or automatic closes the picker and returns true; game detail then refreshes the games.
- The hint under Upload: "Recommended: 1280 × 720 (16:9) or larger, PNG, JPEG or WebP, under 2 MB. Up to 8 MB and 4096 px work. Other shapes are cropped to fit." These are recommendations, never limits the UI enforces.
- Errors show localized text by code: `art_too_large`, `art_bad_image`, `art_not_found`, `art_network`, `art_io`, and a generic fallback. With downloads off the picker says so, offers **Open Advanced settings** (Settings → Advanced) and still offers Upload.

## Edge cases
- **No path:** a Cemu game known only from its save gets GameTDB candidates only.
- **ID without a known region letter:** GameTDB region falls back to `EN`; a wrong guess is a 404 and a miss marker.
- **Offline:** nothing is written; the next fetch retries.
- **Downloads turned off after being on:** cached and custom images keep showing.
- **Two callers fetching at once:** atomic writes keep each file whole; the last one wins.
- **Wrong maker guess for a disc-only Wii U game:** a 404, then a miss marker.
- **A slow host:** a request past the 30 s cap is a network failure, retried on the next fetch, never a miss. On 2026-12-20 GameTDB took about 10 s for the TLS handshake and 14 s per image over a VPN, so its candidates can time out while libretro answers in under a second. Both hosts answered the generic `lemusync/<version>` user agent the same as curl's: no throttling (was V-ART-3, checked with the ignored real-host test in `crates/engine/tests/art.rs`).

## Verify
- **V-ART-1:** the Dolphin icon's license (Dolphin's `COPYING` says most of the repo is GPL-2.0-or-later; the icon's own license is unconfirmed). Spike: before the first public release; until then the icon ships with Dolphin's GPL-2.0-or-later text.
- **V-ART-2:** the app and the daemon resolve the same `<data_dir>` under Flatpak and on Android. Spike: Phase 4 device pass.

## Open questions
- SteamGridDB with a user-supplied key, for wide art.
- Syncing custom art through the repo.
- Console marks (trademarks).
- Wii support (the Dolphin profile is GameCube only).
