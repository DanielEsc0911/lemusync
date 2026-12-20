# Emulator profiles

> **Status:** Draft · **Related:** [rules](../rules.md) (P3, B2), [decisions](../decisions.md) (D7, D8, D9, D55, D56, D57, D58, D59), [players-and-accounts](players-and-accounts.md), [sync-model](sync-model.md), [security](security.md#file-system-confinement), [platforms](platforms/desktop.md) · **Code:** `profiles/`, `crates/core/src/{profile,ini,gc_disc,wiiu_disc,zarchive,game_ref}.rs`, `crates/engine/src/{profiles,games,launch,library}.rs`

## Purpose
Describe, as data, where each emulator keeps saves and how to recognise games, so the engine can sync any emulator safely. Profiles are TOML, ship inside releases, and never contain code ([D8](../decisions.md#d8-emulator-profiles-are-declarative-toml-shipped-inside-releases-2026-10-07)). Only save folders are synced, never an emulator's whole data folder (e.g. not Cemu's `mlc01` with its updates and DLC).

## Layouts
| Layout | Meaning | Examples (Verify) |
|---|---|---|
| `per_game_user_dir` | A folder per game per emulator account | Cemu, RPCS3, Yuzu-family forks |
| `per_game_dir` | A folder per game, no accounts | Dolphin Wii NAND, PPSSPP `SAVEDATA`, Azahar |
| `per_game_file` | A file per game | RetroArch `.srm`, melonDS `.sav`, mGBA, DuckStation per-game cards |
| `container` | One file holds many games | PS1/PS2 shared memory cards, Dolphin GameCube `.raw` cards |

## Tiers
The engine derives the tier. Profiles don't declare it ([D9](../decisions.md#d9-capability-tiers-instead-of-an-allow-list-2026-10-07)).

| Tier | When | Gets |
|---|---|---|
| **Full** | `per_game_user_dir` | Per-game + per-player streams via account mapping, per-game leases, launcher handoff |
| **Standard** | `per_game_dir` / `per_game_file` | Per-game streams and leases. Per-player saves through swapping ([players-and-accounts](players-and-accounts.md#single-user-emulators-standard-tier)) |
| **Basic** | `container`, or game folders with opaque names | One stream and lease for the whole container. Suggests a setting that unlocks Standard |

**Every tier** gets version history, conflict detection, leases, atomic restore with backup, and E2E encryption.

## Schema (v1)
| Field | Type | Meaning |
|---|---|---|
| `schema` | int | Profile schema version (`1`) |
| `id` | string `[a-z0-9-]+` | Stable id. Never renamed |
| `name` | string | Display name (proper noun, not translated) |
| `systems` | [string] | Console ids, e.g. `wiiu`, `ps2` |
| `layout` | enum | See [Layouts](#layouts) |
| `requires_closed` | bool, default `true` | Never snapshot or restore while the emulator runs |
| `platforms.<os>.roots` | [template] | Candidate base folders, in priority order (`os`: windows, macos, linux, android, ios) |
| `platforms.<os>.config_roots` | [string] | Config folder for each entry of `roots`, same order (Cemu keeps `settings.xml` outside its data folder). Optional; defaults to the matching root |
| `platforms.<os>.process` | [string] | Process names for detection; required except on `android` |
| `platforms.android.mirror` | [string] | Android only (D63): subtrees of the emulator's folder copied into the app-private mirror, each relative, `/`-separated, with no `..`, empty or `.` component, `\` or NUL. Android only: a non-empty `mirror` on any other platform is an error, and entries must not repeat or contain one another (`GC` and `GC/USA`). `process` is optional here (Android has none yet) |
| `platforms.android.package` | string | Package name for launching and detection |
| `config_keys` | [{file, format, key, var, default?}] | Read a user-customised path from the emulator's config (`format`: xml, ini, json) into variable `var`; optional `default` is the value used when the key is missing |
| `saves.root` | template | Save root under the base folder |
| `saves.pattern` | template | Path per stream, with captures `{title_id}`, `{account}`. `per_game_user_dir` needs both. `per_game_file` ends with `{game}.<ext>` (the file; its name without the extension is the game key, [D52](../decisions.md#d52-per_game_file-profiles-one-stream-per-file-matched-by-a-gameext-pattern-2026-11-29)), may use `*` for one folder of any name, and has no `[accounts]` |
| `saves.shared` | [template] | Folders shared by all accounts |
| `saves.include` / `saves.exclude` | [glob] | Files that belong to a stream |
| `saves.max_file_mb` | int, default `64` | Per-file size limit for snapshots (disk-fill guard) |
| `accounts` | {root, id_regex, name_file?, name_key?} | Account discovery (multi-user emulators). Without it the install has one implicit account, `main` ([D51](../decisions.md#d51-an-emulator-without-accounts-has-one-implicit-account-main-for-its-whole-install-2026-11-29)) |
| `accounts.create` | {id, max_accounts, name_max_utf16, header, file, vars?, keys[]} | How to write a new account as data, from a closed set of template functions ([players-and-accounts](players-and-accounts.md#creating-a-cemu-account-sp8)). Implemented (`crates/core/src/account_template.rs`) |
| `game_key` | {from, normalize[]} | Which capture identifies the game, and how to normalise it |
| `compat` | [string] | Compat groups whose files are interchangeable |
| `states` | {pattern, include} | Save states (opt-in, [D15](../decisions.md#d15-save-states-are-opt-in-2026-10-07)) |
| `recommend` | [{setting, value, unlocks, how}] | Emulator settings that raise the tier, shown in the UI |
| `games.dirs` | {file, format?, key, count?, recursive?} | Optional. Game folders the emulator lists: `file` in the config root (like `config_keys`). `format = "xml"` (default): `key` is the element path of a repeated element whose text is one absolute folder. `format = "ini"`: `key` is `Section/Prefix`, the folders are `Prefix0` … `Prefix<count - 1>` with `count` as `Section/Key`, empty values skipped, and the optional `recursive` flag (`Section/Key`, default false) makes the file scan recursive. Read only when granted. Cemu: `{ file = "settings.xml", key = "content/GamePaths/Entry" }`; Dolphin: `{ file = "Dolphin.ini", format = "ini", key = "General/ISOPath", count = "General/ISOPaths", recursive = "General/RecursiveISOPaths" }` ([Game discovery](#game-discovery)) |
| `games.scan` | {marker, key, key_last?, name, base?, app?, app_key?, product?, company?} | Optional. A folder holding the XML file `marker` (relative path) is one game, and that folder is its `{game_path}`; `key` and `name` are element paths in the marker, `key_last` keeps the key's last N characters. Each game folder and its direct subfolders are checked. `base` (lowercase hex): only a title whose id starts with it gets a path, others give a name only; the id is `app_key` in the file `app` when that reads, else the whole `key`. `product`: the element a `.wud`/`.wux` is matched by. `company`: the element holding the company code, which with the product code gives a game's art ID ([game-art](ui/game-art.md)). Implemented in `crates/engine/src/games.rs` |
| `games.files` | {suffixes, reader} | Optional. A regular file whose name ends with one of `suffixes` (ASCII case ignored, up to 16) is read by a built-in header `reader` and is one game with that file as its `{game_path}`. Readers: `gc_disc` (`crates/core/src/gc_disc.rs`, [Dolphin](#dolphin-2609b-gamecube)) and `wiiu` (`.wud`/`.wux`/`.wua`, needs `games.scan.product`; [Cemu](#cemu-26-sp10)) |
| `art` | {libretro_system?, gametdb_platform?} | Optional. Identifiers `[A-Za-z0-9_-]{1,64}` naming the libretro-thumbnails system (`Nintendo_-_GameCube`) and the GameTDB platform (`wii`, `wiiu`); never a URL (B2, [D71](../decisions.md#d71-game-art-comes-from-gametdb-and-libretro-thumbnails-downloaded-only-after-the-user-agrees-2026-12-20), [game-art](ui/game-art.md#sources)) |
| `games.language` | {file, key, codes, name} | Optional, needs `games.scan`. The emulator's numeric language setting (`key` in `file`, granted): `codes[n]` is the code for value `n`, and `name` (holding `{lang}` once) is the name element preferred over `games.scan.name` when not empty |
| `games.titles` | {saves?, installed?} | Optional, needs `games.scan`. Path templates (like `saves.root`) of folders whose subfolders each hold `games.scan.marker`. Every title in `saves` is a catalog game (a name, no path unless a folder or file gives one); `installed` titles are only matched against `.wud`/`.wux` product codes. Read only when granted |
| `games.stream_prefix` | bool, default `false` | A catalog game owns every save stream whose key is its key or starts with `<key>-` (`game_ref::owns`, [D55](../decisions.md#d55-dolphin-game-discovery-dolphinini-game-folders-and-a-gamecube-disc-header-reader-2026-11-29)). Without it a stream belongs to the game with the same key |
| `launch.args` | [string] | Arguments to start a game. Each one is a literal or exactly `{game_path}` or `{account}`, the only variables here; each is passed as one argument, never split or joined. `{account}` is the chosen player's account on this device (`play --as`). At least one must be `{game_path}`. `[launch]` has no other field: the executable is always chosen by the user (`[emulators.<id>] exe` in [config](config-and-cli.md#config-file)) and started with argv, never a shell. Without `exe`, a Flatpak install starts as `flatpak run <app id>` ([D56](../decisions.md#d56-without-exe-a-flatpak-install-launches-with-flatpak-run-id-2026-11-29)). Cemu: `["-g", "{game_path}", "-a", "{account}"]` (`-a` takes the hex persistent id for that session only, [LaunchSettings.cpp][cemu-launch]; Verify V-PLAY-1). Dolphin: `["-b", "-e", "{game_path}"]` ([Dolphin](#dolphin-2609b-gamecube)) |

### Templates
Allowed variables: `{base}` `{home}` `{xdg_data}` `{xdg_config}` `{appdata}` `{localappdata}` `{documents}` `{mac_app_support}` `{flatpak:<app-id>}` `{android_storage}` `{exe_dir}` `{tree}`, plus `config_keys` variables and pattern captures. Anything else is a validation error.

The M1a parser (`crates/core/src/profile.rs`) supports `{home}` `{xdg_data}` `{xdg_config}` `{exe_dir}` `{flatpak:<app-id>}` plus `{base}` `{mlc}` and captures; the other variables arrive with the platforms that need them.

`{tree}` is `<files>/trees/<profile id>`, the app-private mirror of the emulator's folder on Android ([D63](../decisions.md#d63-android-reaches-an-emulators-folder-through-saf-via-a-private-mirror-writes-into-that-folder-need-the-users-apply-2026-11-29)). It has a value only when that folder exists; otherwise a root using it is skipped, like a missing `{exe_dir}`.

### Platform tables
The engine reads one table per build: `android` on Android, `linux` everywhere else (`PLATFORM` in `crates/core/src/profile.rs`; macOS and Windows still read `linux` until their SP7 pass).

| Emulator | `[platforms.android]` | Verify |
|---|---|---|
| Dolphin | `roots = ["{tree}"]`, `mirror = ["GC"]`; no `config_roots`, so game discovery is skipped (its folders are content URIs) | V-AND-7, V-AND-8 |

### Example (Cemu; Linux part verified in SP7, Windows is still Verify SP7)
```toml
schema = 1
id = "cemu"
name = "Cemu"
systems = ["wiiu"]
layout = "per_game_user_dir"
requires_closed = true

[platforms.linux]
roots = ["{exe_dir}/portable", "{flatpak:info.cemu.Cemu}/data/Cemu", "{xdg_data}/Cemu"]
config_roots = ["{exe_dir}/portable", "{flatpak:info.cemu.Cemu}/config/Cemu", "{xdg_config}/Cemu"]
process = ["Cemu_relwithdebinfo", "Cemu", "cemu"]

[platforms.windows]
roots = ["{exe_dir}", "{appdata}/Cemu"]
process = ["Cemu.exe"]

[[config_keys]]
file = "settings.xml"              # relative to the matching config root
format = "xml"
key = "content/mlc_path"
var = "mlc"
default = "{base}/mlc01"           # used when the key is missing or empty

[saves]
root = "{mlc}/usr/save"
max_file_mb = 64
pattern = "00050000/{title_id}/user/{account}"
shared = ["00050000/{title_id}/user/common"]

[accounts]
root = "{mlc}/usr/save/system/act"
id_regex = "^8[0-9a-f]{7}$"
name_file = "account.dat"
name_key = "MiiName"

[game_key]
from = "title_id"

[launch]
args = ["-g", "{game_path}", "-a", "{account}"]   # Verify V-PLAY-1
```

## Validation
Rejected at load time, with a clear error. Enforced in `core` and fuzzed:
- Unknown fields (`deny_unknown_fields`), wrong types, unsupported `schema`.
- Template variables not on the allow list. Absolute paths or `..` in patterns.
- Regexes over the size limit. Regexes use the linear-time `regex` crate, which can't backtrack catastrophically.
- Any field that would name an executable. The emulator executable is always picked by the user.

## Discovery
1. For each profile on the current OS: expand `roots` in order. The first that exists is the base.
2. Apply `config_keys` (the user's custom paths inside the emulator's own config).
3. Apply user overrides ([Overrides](#overrides)).
4. Propose grants for the resolved folders. Nothing is read until the user grants it ([security](security.md#file-system-confinement)).
5. Enumerate streams from `saves.pattern` and accounts.

Implemented for `per_game_user_dir` in `crates/engine/src/{profiles,discover}.rs`; fixture test `crates/engine/tests/discovery.rs`. Account ids must match `id_regex` against the whole folder name. `saves.pattern` supports the captures `title_id` and `account` only; any other capture is a config error. A path read from the emulator's own config (`mlc_path`) is not trusted as granted: it goes through the grants and the symlink check like any other. A symlink anywhere below the saves root drops that folder with an `unreadable_folder` warning. If the config file exists but isn't granted, the install is provisional (defaults, possibly stale): scan reports it, sync refuses it.

## Game discovery
Which games are installed, where, and what they are called, so `play` needs no hand-written game paths and every output shows names (spike SP10, 2026-10-27). Read-only: LemuSync reads metadata and never copies, moves or creates game files or folders.

**Catalog cache** (B3): `lemusync games` (`Engine::games`) always reads the disk. Name and game lookups (`status`, `history`, the tray, `play`, `launch_argv`, game references) reuse the last catalog built while no refresh happened (a generation bumped by `Engine::refresh_games`, which every config write, `scan` and sync call), it is younger than 60 s, and no scanned folder or emulator config file changed its modification time; so one command reads the disk once. A build that started before a refresh is not kept. A disc added deep inside a recursive folder shows up in names within 60 s; `launch_argv` and `play` read the disk again once when the game is missing from the cached catalog or its path no longer exists, so it launches at once.

### Cemu 2.6 (SP10)
Source: `cemu-project/Cemu` at tag `v2.6`. Confirmed on Linux against the maintainer's Flatpak (`info.cemu.Cemu`), structure only (element names, file names, folder depth), 2026-10-27.

| Fact | Evidence (v2.6) | Linux Flatpak |
|---|---|---|
| Game folders the user added are `settings.xml` → `content/GamePaths/Entry`, one absolute path per `Entry` text, no attributes | `CemuConfig.cpp` L124–139 (load), L421–426 (save); root `content`, L22 | Confirmed: `content/GamePaths/Entry`, no attributes |
| Cemu scans each game folder recursively. A folder with `content/`, `code/` and `meta/` is an unpacked title; files ending `.wud`, `.wux`, `.iso`, `.wua`, `.wuhb` or named `title.tmd` are titles too. It also scans `mlc01/usr/title/*` | `TitleList.cpp` L268–289, L328–347, L350–400 | Unpacked titles sit one level below each game folder, next to `.wua`/`.wux` files |
| A title list cache `title_list_cache.xml` in the user data folder: `title_list/title` with attributes `titleId` (16 hex), `version`, `sdk_version`, `group_id`, `app_type` and children `region`, `name`, `format`, `path`, `sub_path`. `format`: 1 folder, 2 WUD/WUX, 3 WUA, 4 NUS, 5 WUHB | `main.cpp` L139; `TitleList.cpp` L49–144; `TitleInfo.h` L124–133 | **Absent** in `data/Cemu` although two game folders are set. Not used (see V-GAME-2) |
| The display name is `meta/meta.xml` → `menu/longname_<lang>`, in the console language from `settings.xml` `console_language`, else `longname_en`, else "Unknown Title". Newlines become spaces. A custom name from `content/GameCache/Entry/custom_name` wins in the game list | `TitleInfo.cpp` L711–725; `ParsedMetaXml.h` L90–96; `wxGameList.cpp` L320–333; `CemuConfig.cpp` L143–160 | `meta.xml`: root `menu`, children `title_id` (`type="hexBinary" length="8"`, 16 hex) and `longname_en`, `longname_es`… |
| `-g <path>` accepts a title folder holding `content/`, `meta/` and `code/`, or a `.rpx` inside `code/` next to `content/` and `meta/` (both resolve to the same folder title), or a `.wud`/`.wux`/`.iso`/`.wua`/`.wuhb` file or `title.tmd` | `LaunchSettings.cpp` L124–132 → `MainWindow::FileLoad` L471–474 → `TitleInfo::DetectFormat`, `TitleInfo.cpp` L180–284 (folder L274–282, `.rpx` L186–201) | Not launched (the maintainer's games stay untouched); the M1b test day (2026-10-21) launched a `.wux` set in `games.<key>`, which still wins |
| `.wua` is a ZArchive holding one `<titleId>_v<version>` folder per title; `.wud`/`.wux` are disc images. Reading their `meta.xml` needs the archive or image reader | `TitleInfo.cpp` L57–111, L142, L217–262 | `.wua` and `.wux` present |

**Names, files and archives** (2026-11-29, [D57](../decisions.md#d57-cemu-names-from-save-metaxml-wudwux-matched-by-the-product-code-in-sector-0-2026-11-29), [D58](../decisions.md#d58-wua-zarchive-titles-read-with-ruzstd-2026-11-29)). Sources: Cemu `v2.6` and `Exzap/ZArchive@965b66c` (master, 2025-08-30). Structure confirmed on the maintainer's PC (Flatpak Cemu 2.6, one `.wux`, two `.wua`, three saves), 2026-11-29.

| Fact | Evidence | Maintainer's PC |
|---|---|---|
| `console_language` is a number: `JA=0 EN=1 FR=2 DE=3 IT=4 ES=5 ZH=6 KO=7 NL=8 PT=9 RU=10 TW=11`, default EN | Cemu `src/config/CemuConfig.h` L160–174, L401; `CemuConfig.cpp` L50 | `<console_language>5</console_language>` directly under `content` |
| The `meta.xml` suffix for each: `ja en fr de it es zhs ko nl pt ru zht` (ZH is `zhs`, TW is `zht`). CR and LF in a long name each become a space | `src/Cafe/TitleList/ParsedMetaXml.h` L90–96, L124–151 | `longname_en`, `longname_es`, `longname_zhs`…; some empty; some files start with a UTF-8 BOM |
| The shown name is the language's long name, else English | `TitleInfo.cpp` L711–722 | |
| A title's own id (base `00050000`, update `0005000e`, DLC `0005000c`) is `code/app.xml` → `app/title_id`; an update's `meta.xml` keeps the base game's `title_id` | `TitleInfo.cpp` L556–559, L621–657 | `[Update] [0005000e101c9400]/meta/meta.xml` has `title_id` `00050000101C9400` |
| Save `meta.xml`: `mlc01/usr/save/00050000/<low id>/meta/meta.xml` with `product_code` (`WUP-P-ALZE`), `title_id`, `longname_<lang>` | `ParsedMetaXml.h` L80–87 | Confirmed for all three saves |
| `.wux`: u32 LE magic `WUX0` and `0x1099D02E`, u32 sector size (0x100 ≤ size < 0x10000000), u64 uncompressed size at 0x10, header 0x20 bytes; a u32 index per sector follows; stored sectors start at the next multiple of the sector size; disc sector `i` is stored sector `index[i]`. A file without the magic is a plain `.wud` | `src/Cafe/Filesystem/WUD/wud.h` L3–10, L25–26; `wud.cpp` L7–62 (magic L26, bounds L33, offsets L40–44), L107 | Sector size 0x8000, index[0] = 0, sector 0 at 0x2F0000 |
| Disc sector 0 starts with the product code in clear | (data) | `WUP-P-ALZE-00-551USA-0`, the same as the save's `product_code` |
| `.wua` = ZArchive: data in 64 KiB blocks, each zstd-compressed, or stored raw when compression doesn't make it smaller (stored size exactly 64 KiB); the last block is zero-padded | `include/zarchive/zarchivecommon.h` L70–71; `src/zarchivewriter.cpp` L137–158, L194–201 | |
| Footer, the last 144 bytes, big-endian: six `{offset u64, size u64}` (compressed data, offset records, names, file tree, meta directory, meta data), 32-byte hash, u64 total size, u32 version `0x61BF3A01`, u32 magic `0x169F52D6`. The reader requires magic, version, total size = file size, every section inside the file | `zarchivecommon.h` L247–300; `src/zarchivereader.cpp` L43–70 | Confirmed on both `.wua` |
| Offset record (40 bytes): u64 base offset, then 16 u16 sizes minus one; block `n` is record `n/16`, at base + the sizes (each +1) before it, relative to the compressed-data section | `zarchivecommon.h` L105–131; `zarchivereader.cpp` L327–356 | |
| Tree entry (16 bytes): u32 name offset with the top bit set for a file; a file has offset low, size low, then high 16 bits of each (offset low half, size high half); a folder has first child index and child count. Root is entry 0 with name offset `0x7FFFFFFF`; tree written breadth-first, each folder's children contiguous | `zarchivecommon.h` L133–245; `zarchivewriter.cpp` L259–316 | Root has one child |
| Names: a length byte, or with its top bit set a second byte holding bits 7–14, then the bytes; matched with ASCII case ignored | `zarchivewriter.cpp` L225–256; `zarchivecommon.h` L346–361 | Name table stored plain |
| Cemu's own `.wua` root folder is `<16 hex title id>_v<version>` | `TitleInfo.cpp` L57–111 | Both name it `0000000000000000_v0` (a placeholder), so the title comes from the `meta.xml` inside |

**What LemuSync does with it** (the `[games]` profile section, [Schema](#schema-v1)): read the game folders from `content/GamePaths/Entry` (plus the user's own `game_dirs`), and in each folder and its direct subfolders take `meta/meta.xml` → `menu/title_id`, last 8 hex digits lowercased (the save key, as in `00050000/<key>`), and the name. The game's `{game_path}` is that folder: Cemu accepts it as well as the `.rpx`, and passing the folder needs no listing of `code/` (P1). A `games.<key>` entry in `config.toml` always wins, so a path that already worked is never replaced. One level deep, not recursive like Cemu: that is the layout found, and it bounds the scan.

- **Base games only get a path.** The title's own id is `code/app.xml` → `app/title_id` when that file reads, else `meta.xml`'s `title_id`; only one starting `00050000` gives a launch path. An `[Update]` or `[DLC]` folder still gives the game its name. Before this, the maintainer's Breath of the Wild launched its `[Update]` folder.
- **Names** follow Cemu's `console_language` (`longname_<code>`), else `longname_en`; control characters, CR and LF become spaces.
- **Titles with a save**: every `mlc01/usr/save/00050000/*/meta/meta.xml` (the `{mlc}` folder from `settings.xml`, granted) makes that title a catalog game with its name, even without a game file (no path: `play` says to set `games.<key>`).
- **`.wud`/`.wux`** in the game folders (the same one-level rule): sector 0 (offset 0 for a `.wud`, through the index table for a `.wux`) gives the product code `WUP-<A-Z>-<4 A-Z/0-9>`, matched to `product_code` of a base title's save `meta.xml` or installed title's `meta.xml` (`mlc01/usr/title/00050000/*/meta/`). Matched: that title's key and name, the file as `{game_path}`. Unmatched: not listed, as there is no key to give it; `games.<key>` in `config.toml` still works.
- **`.wua`**: `core::zarchive` reads the footer, then only the tree entries and names on the way: root → the folders named `<16 hex>_v<n>` (a `00050000` id first) → `meta/meta.xml` and `code/app.xml`. Only the blocks those files span are read and decompressed with `ruzstd`. The title's own id must be a base game and, when the folder id is not zero, equal it; otherwise the file is skipped.
- **Precedence**, one entry per key: `games.<key>` > unpacked base folder > `.wua` > `.wud`/`.wux` > none (name only). Within one source; between sources the emulator's folders win over `game_dirs` as before.
- **Catalog cache**: each listed title's `meta.xml` and `app.xml` are watched too (up to 512 files per install), so a name rewritten in place shows up at the next lookup; past that cap, the launch-miss refresh and the 60 s age cover it.

**Limits** (B2): `settings.xml` and each `meta.xml`/`app.xml` are read only if regular files under 1 MiB, never through a symlink; a `DOCTYPE` is rejected (`roxmltree` refuses DTDs by default, so no entity expansion); at most 5,000 entries per folder; game folders must be absolute and without `..` (a `..` entry, even one the user's own Cemu wrote, is dropped rather than resolved: resolving it would read a folder nobody listed; the user can list the real folder in `game_dirs`); the launch path is that folder or file, passed as one argv element, never through a shell, and it is absolute, so it can't be read as an option; names are stripped of control characters, trimmed and capped at 200 characters; a key must be 8 hex digits. Game files are opened like Dolphin's (`O_NOFOLLOW | O_NONBLOCK`, regular file checked on the handle). A `.wud`/`.wux` read is 32 bytes at 0, 4 bytes of index and 32 bytes of sector 0, each offset checked against the file size. A `.wua` read is the 144-byte footer, 16 bytes per tree entry, at most 4,096 entries of the root and 256 of any other folder, at most 16 title folders tried, names inside the name table (only their length is read unless it matches the name looked for; a root name longer than 28 bytes, the longest title folder name, is skipped unread), each 40-byte offset record once and at most one 64 KiB block per 64 KiB of the file; the whole lookup stops at 512 reads or 4 MiB read (the maintainer's two `.wua` take 23 and 27 reads). Every section is checked against the file size and every block against the compressed-data section, each block must decompress to exactly 64 KiB with a zstd window of at most 64 KiB (libzstd writes a 64 KiB block as a single-segment frame whose window is its content size; both `.wua` decode with it), and a file over 1 MiB is refused. The readers (`wiiu_disc`, `zarchive`) have no I/O and are tested with truncated, mutated, random and lying-size input.

### Dolphin 2609b (GameCube)
Source: `dolphin-emu/dolphin` at tag `2609b` (paths under `Source/Core/`). Confirmed on Linux against the maintainer's Flatpak `org.DolphinEmu.dolphin-emu` 2609b, structure only (key names, magic bytes, offsets), 2026-11-29 ([D55](../decisions.md#d55-dolphin-game-discovery-dolphinini-game-folders-and-a-gamecube-disc-header-reader-2026-11-29)).

| Fact | Evidence (2609b) | Linux Flatpak |
|---|---|---|
| `Dolphin.ini` is in `<user>/Config` for a portable (`<exe dir>/user`) or legacy (`~/.dolphin-emu`) user folder, and in `$XDG_CONFIG_HOME/dolphin-emu` (else `~/.config/dolphin-emu`) otherwise, always in Flatpak | `UICommon/UICommon.cpp` L436–475; `Common/FileUtil.cpp` L842, L882; `Common/CommonPaths.h` L31, L51, L104 | `config/dolphin-emu/Dolphin.ini` |
| Game folders: `[General]` `ISOPaths` (count, default 0) and `ISOPath0` … `ISOPath<count - 1>`; empty values are skipped. `RecursiveISOPaths` (default false) scans every subfolder | `Core/Config/MainSettings.cpp` L345, L350–367; `Core/Config/UISettings.cpp` L17 | `ISOPaths = 1`, `ISOPath0 = <absolute folder>`, no `RecursiveISOPaths` |
| INI rules: `[` at the line start opens a section (to the first `]`), a repeated section continues the first; `key = value` trimmed of spaces, tabs, CR, LF, one pair of `"` removed; a repeated key keeps the last value (`insert_or_assign`); sections and keys match in any case; `#` at the line start is a comment, `;` is not; a UTF-8 BOM and a trailing CR are dropped; lines starting `$`, `+`, `*` are raw lines, not keys | `Common/IniFile.cpp` L20–37, L47–54, L130–139, L239–317; `Common/IniFile.h` L64; `Common/StringUtil.cpp` L222–253 | Booleans are written `True`/`False` |
| A boolean is `true`/`false` in any case, or a number equal to 1 or 0 | `Common/StringUtil.cpp` L269–281 | |
| Dolphin lists files ending `.gcm .tgc .bin .iso .ciso .gcz .wbfs .wia .rvz .nfs .wad .dol .elf .json`, ASCII case ignored; the recursive scan uses `fs::recursive_directory_iterator` (directory symlinks not followed) | `UICommon/GameFileCache.cpp` L28–37; `Common/FileSearch.cpp` L34–45, L72–75 | `.rvz` files in the listed folder |
| A disc is GameCube when the big-endian u32 at 0x1C is `C2 33 9F 3D`; Wii when the one at 0x18 is `5D 1C 9E A3` (checked first) | `DiscIO/Volume.cpp` L121–124 | `.rvz` disc header copy: `C2 33 9F 3D` at file offset 0x74 |
| Game id: the 6 bytes at disc offset 0 (game code 4, maker code 2); disc number at byte 6; internal name: 0x60 bytes at 0x20, cut at the first NUL, Shift-JIS for NTSC-J discs else Windows-1252 | `DiscIO/VolumeDisc.cpp` L19–60, L150–165, L177–180; `DiscIO/Volume.cpp` L39–44 | `GZ2E01` at file offset 0x58, name at 0x78 |
| WIA/RVZ: magic `WIA\x01` / `RVZ\x01`; header 1 is 0x48 bytes, header 2 follows it and holds a 0x80-byte `disc_header` copy after four u32 fields, so at file offset 0x58 | `DiscIO/WIABlob.h` L40–41, L81–119; `DiscIO/WIABlob.cpp` L127–134 | File starts `RVZ\x01` |
| CISO: magic `CISO`, u32 block size, then a block map (1 = stored) filling a 0x8000-byte header; stored blocks follow in order, so disc offset 0 is file offset 0x8000 when map entry 0 is 1 | `DiscIO/CISOBlob.h` L15–30; `DiscIO/CISOBlob.cpp` L20–33, L62–72 | |
| A GCI-folder save file is named `<maker>-<game code>-<file name>.gci` | `Core/HW/GCMemcard/GCMemcardDirectory.cpp` L42–61 | `GC/USA/Card A/01-GZ2E-….gci` |
| `-e <file>` boots a file, `-b` runs without the main window; in batch mode the window closing at emulation stop quits Dolphin | `UICommon/CommandLineParse.cpp` L87–91, L114–116; `DolphinQt/Main.cpp` L198, L219–228; `DolphinQt/MainWindow.cpp` L238–241, L934–938 | Not launched here (V-LIB-2) |

**What LemuSync does with it** (`profiles/dolphin.toml`): read the folders from `Dolphin.ini` with those INI rules (`crates/core/src/ini.rs`), scan each one for files ending `.iso`, `.gcm`, `.ciso`, `.rvz` or `.wia` (case ignored; `.nkit.iso` ends with `.iso`), recursively only when `RecursiveISOPaths` is true, and read each file's disc header (`crates/core/src/gc_disc.rs`): at offset 0 for ISO/GCM, 0x58 for WIA/RVZ, 0x8000 for CISO. A GameCube disc with a 6-character alphanumeric id is one game: key `<maker>-<game code>` lowercased (`GZ2E01` → `01-gz2e`), name from the header, the file as `{game_path}`. Several files with the same id (two discs, two copies) are one game: the lowest disc number wins, then the first path, also across folders of the same source. `.gcz` is skipped (its header is compressed; P1), and so are `.tgc`, `.bin`, `.wbfs`, `.nfs`, `.dol`, `.elf` and Wii discs (the profile covers GameCube saves only). Names of NTSC-J discs are kept only when plain ASCII: Shift-JIS is not decoded (names are cosmetic, P1). The user's own `game_dirs` are scanned one level (files directly in them).

The key is the prefix of every `.gci` Dolphin writes for the game, so with `stream_prefix` the game `01-gz2e` owns the save streams `01-gz2e-gczelda2`, `01-gz2e-…` (the dash is required: `01-gz2e` never owns `01-gz2ex-…`). One pure function, `game_ref::owns` with `game_ref::owner` for the longest match, decides it for names (`name_in`), `launch_argv`, the library, recent games, the tray and `play`. Status and history stay per stream ([D52](../decisions.md#d52-per_game_file-profiles-one-stream-per-file-matched-by-a-gameext-pattern-2026-11-29)) and show the game's name. `play` on the disc key runs one session over every stream the disc owns ([D59](../decisions.md#d59-a-gamecube-game-is-played-as-one-session-over-every-save-file-of-that-game-2026-11-29), [sync-model §Play sessions](sync-model.md#play-sessions)); on a stream key, over that stream alone. A command that works on one stream (`history`, `restore`, `resolve`) takes either one of the player's save stream keys (that stream) or the disc key: then the disc must own exactly one of the player's streams (`game_ref::owner`), else it stops with `game_no_save` (none) or `game_many_saves` (several, listed by key) before anything starts ([config-and-cli](config-and-cli.md#commands)). The set of `stream_prefix` emulators comes from the bundled profiles, the only profiles the engine loads.

**Limits** (B2): `Dolphin.ini` is read only when granted, as a regular file under 1 MiB, never through a symlink; at most 256 folders; each must be absolute and without `..`; a recursive scan goes at most 4 levels down, looks at 5,000 readable entries per folder and 50,000 in all (it ends as soon as that total is spent), and never follows a symlink (`DirEntry::file_type` does not follow one, so a link is neither file nor folder); only regular files with a listed suffix are opened, read-only, with `O_NOFOLLOW | O_NONBLOCK` on Unix and checked to be a regular file on the open handle (so a file swapped for a symlink or a FIFO after the listing is never followed or waited on; elsewhere an `lstat` check before opening), at most 0xD8 bytes at offset 0 plus 0x80 at 0x8000 for a CISO; names are cleaned like Cemu's. The INI and header parsers have no I/O and are tested with truncated, mutated and random input.

**Launch:** `["-b", "-e", "{game_path}"]`, the disc image as one argv element. Without `exe`, the Flatpak install starts as `/usr/bin/flatpak run org.DolphinEmu.dolphin-emu -b -e <file>` (`flatpak` found at an absolute path only) ([D56](../decisions.md#d56-without-exe-a-flatpak-install-launches-with-flatpak-run-id-2026-11-29)); a native or portable install needs `exe`. Whether that process stays until emulation stops is V-LIB-1 and V-LIB-2.

## Overrides
Per device: base path, extra roots, include/exclude tweaks, disable a profile. **Local custom profiles** (same schema) live in `<config dir>/profiles/` and are trusted because the user created them. Both are editable in UI → Settings → Emulators → Advanced, in the CLI, and in the config file ([config-and-cli](config-and-cli.md)).

## Initial set (Phase 1)
| Emulator | Layout → tier | Linux default (SP7) | Other platforms (Verify SP3/SP5/SP7) |
|---|---|---|---|
| Cemu | `per_game_user_dir` → Full | Full: `user/<account>/` per title, plus `user/common` | Windows, macOS (Android port: verify) |
| RetroArch | `per_game_file` → Standard (honours "sort saves by core") | Standard: `saves/<core>/<rom>.srm` | All, including Android and iOS |
| Dolphin | **Bundled: GC GCI folders, `per_game_file` → Standard** (`profiles/dolphin.toml`, no accounts; games from `Dolphin.ini` and disc headers, `[launch] args = ["-b", "-e", "{game_path}"]`, [Dolphin](#dolphin-2609b-gamecube)). Not covered: Wii NAND (`per_game_dir`), `.raw` cards (`container` → Basic), a custom `GCIFolderAPath` | GC: GCI folder is the default → Standard | Windows, macOS, Android |
| DuckStation | Shared card → Basic. Per-game cards → Standard (recommended setting) | Per-game card (by title) is the default → Standard | Windows, macOS, Android |
| PCSX2 | `.ps2` file → Basic. Folder memory cards → Standard (recommended setting) | `Mcd001.ps2` file → Basic | Windows, macOS |

These five cover every layout and both ways of handling players. Draft profiles and fixture trees: `profiles/<id>.toml`, `profiles/fixtures/<id>/` (the Cemu profile is loaded and tested by `crates/core`).

### Linux paths (SP7)
Verified 2026-10-08 on Fedora 44 x86_64. Flatpak trees were read from real installs (names only). Native and portable rules come from the upstream source at the tested version. Process names are what `ps -o comm` shows; Linux truncates `comm` to 15 characters, so discovery must match the full executable name (`/proc/<pid>/exe` or `cmdline`), not `comm`. The engine's Linux probe lists `/proc` each poll and reads `exe` (file name, ` (deleted)` stripped) and `comm` only for pids it hasn't seen, re-reading `comm` of known pids and re-reading `exe` when `comm` changed (an `exec`). When `exe` is unreadable (another user's process) it falls back to `comm`, where a full 15-byte `comm` also matches a longer name it starts, so a running emulator is never missed (I3).

| Emulator (version) | Base roots, in the emulator's own order | Config file → save-path key | Process | Default save layout |
|---|---|---|---|---|
| Cemu 2.6 (Flatpak `info.cemu.Cemu`) | Portable: folder `portable/` next to the executable (or next to the AppImage, via `$APPIMAGE`). Else data `$XDG_DATA_HOME/Cemu` (`~/.local/share/Cemu`), config `$XDG_CONFIG_HOME/Cemu`. Flatpak: `~/.var/app/info.cemu.Cemu/data/Cemu` + `…/config/Cemu` ([CemuApp.cpp][cemu-app]) | `settings.xml` → `content/mlc_path` (empty = `<data>/mlc01`, [ActiveSettings.cpp][cemu-mlc]) | `Cemu_relwithdebinfo` (Flatpak binary started by `Cemu-wrapper`; `comm` shows `Cemu_relwithdeb`). Arch package `cemu-bin`: `/usr/bin/cemu`, lowercase (CachyOS, file name only, not launched) | `mlc01/usr/save/00050000/<title_id>/user/<account>/` + `user/common/`, accounts in `mlc01/usr/save/system/act/<id>/account.dat` ([players-and-accounts](players-and-accounts.md#cemu-accounts-sp7)) |
| RetroArch 1.22.2 (Flatpak `org.libretro.RetroArch`) | `$XDG_CONFIG_HOME/retroarch`, else `~/.config/retroarch` ([platform_unix.c][ra-unix]). Flatpak: `~/.var/app/org.libretro.RetroArch/config/retroarch`. Portable/AppImage: Verify SP7 | `retroarch.cfg` → `savefile_directory` (Flatpak writes it with a leading `~`), `savefiles_in_content_dir`, `sort_savefiles_enable` (default `true`), `sort_savefiles_by_content_enable` (default `false`) ([configuration.c][ra-cfg]) | `retroarch` | `saves/[<content dir>/][<core library name>/]<rom name>.srm` ([runloop.c][ra-run]) |
| Dolphin 2606a (Flatpak `org.DolphinEmu.dolphin-emu`) | `portable.txt` next to the exe → `<exe dir>/user`; else `$DOLPHIN_EMU_USERPATH`; else `~/.dolphin-emu` if it exists (never in Flatpak); else data `$XDG_DATA_HOME/dolphin-emu`, config `$XDG_CONFIG_HOME/dolphin-emu` ([UICommon.cpp][dol-ui]). Flatpak: `~/.var/app/org.DolphinEmu.dolphin-emu/data/dolphin-emu` + `…/config/dolphin-emu` | `Dolphin.ini` `[Core]` → `SlotA`/`SlotB` (device type, default `8` = GCI folder), `GCIFolderAPath`/`GCIFolderBPath`, `MemcardAPath`/`MemcardBPath` (`.raw`) ([MainSettings.cpp][dol-main]) | `dolphin-emu` (Flatpak binary started by `dolphin-emu-wrapper`) | GC: `GC/<USA\|EUR\|JAP>/Card A/<maker>-<game id>-<name>.gci`. Wii: `Wii/title/<high>/<low>/data/` ([NandPaths.cpp][dol-nand]) |
| DuckStation 0.1-9482-g0a53bc47c (Flatpak `org.duckstation.DuckStation`) | `portable.txt` or `settings.ini` next to the exe/AppImage → that folder; else `$XDG_CONFIG_HOME/duckstation` when the variable is set (always in Flatpak); else `~/.local/share/duckstation` ([host.cpp][ds-host]). Flatpak: `~/.var/app/org.duckstation.DuckStation/config/duckstation` | `settings.ini` `[MemoryCards]` → `Directory` (default `memcards`), `Card1Type` (default `PerGameTitle`), `Card2Type` (default `None`), `Card1Path`, `UsePlaylistTitle` ([settings.cpp][ds-set]) | `duckstation-qt` | `memcards/<title>_1.mcd` (`PerGame`: `<serial>_1.mcd`; `Shared`: `shared_card_1.mcd`) |
| PCSX2 v2.8.2 (Flatpak `net.pcsx2.PCSX2`) | `portable.ini` or `portable.txt` next to the exe (the `.txt` may hold a custom path) or `-portable`; else `$XDG_CONFIG_HOME/PCSX2`; else `~/.config/PCSX2` ([Pcsx2Config.cpp][p2-cfg]). Flatpak: `~/.var/app/net.pcsx2.PCSX2/config/PCSX2` | `inis/PCSX2.ini` → `[Folders] MemoryCards` (default `memcards`), `[MemoryCards] Slot1_Filename` (default `Mcd001.ps2`), `Slot1_Enable`, `Multitap*_Slot*_*` | `pcsx2-qt` | `memcards/Mcd001.ps2` file card (container). A folder card is a directory with the same name holding `_pcsx2_superblock`, `_pcsx2_index` and one folder per save ([MemoryCardFolder.cpp][p2-folder]) |

Evidence commands: `flatpak list --app --columns=application,version`; `find ~/.var/app/<id> -maxdepth N` (names only); `grep` of the generated config files for key names; RetroArch, DuckStation and PCSX2 were launched once for 15 s to create their default trees, with `ps -eo comm,args` sampled while running. Cemu and Dolphin process names come from the Flatpak's `command` metadata and wrapper script (not launched, to protect the maintainer's data). Seen live on the M1a test day (2026-10-20): `lemusync doctor` reported `cemu running` while Cemu was open, for the Flatpak on Fedora and for `cemu-bin` on CachyOS.

[cemu-app]: https://github.com/cemu-project/Cemu/blob/v2.6/src/gui/wxgui/CemuApp.cpp
[cemu-mlc]: https://github.com/cemu-project/Cemu/blob/v2.6/src/config/ActiveSettings.cpp
[ra-unix]: https://github.com/libretro/RetroArch/blob/v1.22.2/frontend/drivers/platform_unix.c
[ra-cfg]: https://github.com/libretro/RetroArch/blob/v1.22.2/configuration.c
[ra-run]: https://github.com/libretro/RetroArch/blob/v1.22.2/runloop.c
[dol-ui]: https://github.com/dolphin-emu/dolphin/blob/2606a/Source/Core/UICommon/UICommon.cpp
[dol-main]: https://github.com/dolphin-emu/dolphin/blob/2606a/Source/Core/Core/Config/MainSettings.cpp
[dol-nand]: https://github.com/dolphin-emu/dolphin/blob/2606a/Source/Core/Common/NandPaths.cpp
[ds-host]: https://github.com/stenzek/duckstation/blob/0a53bc47c3fa2b073c1cd856583118c25cd01739/src/core/host.cpp
[ds-set]: https://github.com/stenzek/duckstation/blob/0a53bc47c3fa2b073c1cd856583118c25cd01739/src/core/settings.cpp
[p2-cfg]: https://github.com/PCSX2/pcsx2/blob/v2.8.2/pcsx2/Pcsx2Config.cpp
[p2-folder]: https://github.com/PCSX2/pcsx2/blob/v2.8.2/pcsx2/SIO/Memcard/MemoryCardFolder.cpp

## Known special cases
- **Ryujinx and forks (Switch):** save folders have opaque names, and only an internal index maps them to title IDs → Basic until an index reader exists (its own decision entry per [D7](../decisions.md#d7-no-game-save-format-parsing-in-core-2026-10-07)).
- **Portable installs:** `{exe_dir}` root. The executable path comes from the user's launcher setup.
- **Flatpak / Snap / AppImage / EmuDeck / RetroDECK:** listed as extra roots.
- **Android `Android/data`:** not readable by other apps on modern Android ([platforms/android](platforms/android.md#storage-access)). The profile's `recommend` tells users how to move the emulator's folder.

## Authoring and tests
- Fixture trees: `profiles/fixtures/<id>/<case>/`, with `expected.toml` listing the streams the scan must find.
- Each profile file starts with a comment recording the verification evidence: emulator version, OS, date.
- Workflow: the `lemusync-emulator-profile` skill.

## Verify
- **V-PROF-1** Windows and macOS paths, config keys and process names for the initial set; Linux portable/AppImage process names and RetroArch's Linux portable mode; PCSX2 folder-card save-folder naming on a real card (spike SP7). Linux Flatpak and native rules: [Linux paths (SP7)](#linux-paths-sp7). The Windows, macOS and CachyOS passes are deferred by the maintainer (2026-10-08).
- **V-PROF-2** Android save locations and accessibility for each emulator (SP3).
- **V-PROF-4** Dolphin (GC GCI folder, Linux Flatpak, SP7 evidence plus fixtures and engine tests): a live sync of a real `.gci` through `lemusync` on the maintainer's machine; a restore onto a device with no region folder yet (`save_location_unknown` until Dolphin has created `GC/<region>/Card A`).
- **V-PROF-3** Which iOS emulators expose saves in the Files app (SP5).
- **V-GAME-1** Cemu `GamePaths` and `meta.xml` on Windows, macOS and native Linux (`cemu-bin`), and the game folders' usual depth there (SP10). Source says the same code path runs everywhere; only Flatpak was seen.
- **V-GAME-2** When Cemu 2.6 writes `title_list_cache.xml` (source: on a finished scan that changed the list, `TitleList.cpp` L320–323, in the user data folder) and why the maintainer's Flatpak has none. Not needed any more for names: `.wua`/`.wux` are read directly (D57, D58) (SP10).
- **V-GAME-4** A `.wud`/`.wux` of a game with neither a save nor an installed title is not listed (no product code to match). Whether the WUD's encrypted partition table could give the title id without keys is unchecked (P1 says no for now).
- **V-GAME-5** `.wua` files written by tools other than Cemu (for example `zarchive` CLI) with a real title id in the root folder name, and archives holding base, update and DLC together: only built in tests so far. The reference reader's two-byte name length (`zarchivereader.cpp` L370) uses the first byte twice; LemuSync follows the writer (L241–242); names that long never occur on the path read.
- **V-LIB-1** `flatpak run <id>` stays in the foreground until the emulator exits, and the sandboxed process name matches the profile's `process` (D56; engine tests use a fake `flatpak` script; live check in the library plan's Task 5).
- **V-LIB-2** Dolphin `-b -e <file>` exits when emulation stops, under Flatpak too (source: `DolphinQt/MainWindow.cpp` L934–938 quits in batch mode; not run on a device yet).

## Open questions
Schema gaps found by SP7 (config outside the base is solved by `platforms.<os>.config_roots`; the drafts in `profiles/` work around them with comments; resolve in Phase 1 before adopting):
- **Extra captures.** RetroArch's core folder has no capture (`{core}`) and the RetroArch draft matches it with a glob. Dolphin's region folder is the `*` component of its pattern (no `{region}`).
- **Two layouts in one emulator.** Dolphin has Wii NAND (`per_game_dir`) and GameCube cards (`per_game_file` or `container`). One profile declares one `layout`; the bundled Dolphin profile covers the GameCube card folder only.
- **Config value forms.** RetroArch paths may start with `~` or be `default`; DuckStation and PCSX2 folders are relative to the data root.
[cemu-launch]: https://github.com/cemu-project/Cemu/blob/main/src/config/LaunchSettings.cpp
