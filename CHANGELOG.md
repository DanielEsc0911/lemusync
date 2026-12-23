# Changelog

All notable changes to this project. Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Versions follow [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Fixed
- The tray's "Quit" stopped the sync and left the app open. It is now "Close app": it closes the app window and the sync keeps running ([D80](docs/decisions.md#d80-the-tray-closes-the-app-never-the-sync-2026-12-22)).
- On Linux, stopping or restarting the daemon no longer closes an emulator that LemuSync started, and the emulator's memory no longer counts as the daemon's ([D81](docs/decisions.md#d81-emulators-the-daemon-starts-get-their-own-systemd-scope-2026-12-22)).
- Opening a game in a narrow window and then widening it (or shrinking far and coming back) now moves the detail to the side pane instead of leaving it stuck.
- A Cemu Update or DLC folder was used as the game's launch path; the base game's file is used now.
- On Linux, LemuSync could start GNOME Keyring and take the desktop's secret store from KWallet when linger started the daemon before login. The keystore client now never starts, unlocks or creates a secret store: it waits, with backoff, until the session's own store (whatever provides it) is there ([D38](docs/decisions.md#d38-the-linux-keystore-client-never-starts-unlocks-or-creates-a-store-2026-10-29)).
- `lemusync service install` binds the daemon to the graphical session (`graphical-session.target`), so it no longer starts at boot under linger; `install` and `uninstall` also remove links an older unit left behind ([D39](docs/decisions.md#d39-the-desktop-unit-starts-with-the-graphical-session-2026-10-29)).
- Tests no longer touch the real keystore: `lemusync doctor` under `LEMUSYNC_TEST_ROOT` wrote a probe item to it.

### Changed
- **Breaking:** every command that takes a game accepts an alias, the game key or its name typed loosely (case, punctuation, accents and region tags like `(USA)` ignored): `play <game> [--emu <id>] [--as <player>]`, `history <game> [--emu] [--as]`, `restore <game> <what> [--emu] [--as] [--yes]`, `resolve <game> <version>`, `lease release --force <game>`. `history` and `restore` default to the only player. The old `play <emulator> <game>` and `<player> <emulator> <game>` forms are gone.
- The project is renamed from LeemuSync to LemuSync (lemur + emu + sync). Binaries, app id, env vars, local folders and the remote storage prefix change with no migration ([D33](docs/decisions.md#d33-the-project-is-named-lemusync-2026-10-27)).

### Added
- Game page: each player's history shows the two newest versions and a faded peek of the next, with **Show more** / **Show less**.
- Game page: a three-dot menu replaces **Change image**, with **Change banner…**, **Rename…**, **Aliases…** and **Game info**.
- The page banner has its own image, separate from the card's, and can be **No banner**. From the terminal: `lemusync art list --banner` and `lemusync art set --banner` (with `--none`).
- The game page opens with a banner of the game's art, with its title and actions over it.
- Games without art show their title on a coloured tile, a different colour for each game.
- Search and sort on Games (needs attention, name, last synced); the sort is remembered per device in `ui.games.sort`. `lemusync games --search <text>` finds games from the terminal ([D75–D77](docs/decisions.md#d75-the-game-page-header-is-a-banner-with-a-scrim-no-blur-2026-12-20)).
- Game art in the library: each game card shows an image on its label, horizontal first (libretro-thumbnails title screens and snaps, then box art and GameTDB covers). Downloads start only after you agree; the Games screen asks once, and Settings → Advanced has the switch. Change a game's image or upload your own (PNG, JPEG or WebP; 1280 × 720 or larger recommended, up to 8 MB and 4096 px) from the game's detail. The CLI has `lemusync art list|set|fetch`; the config has `art.download` and `art.choice.<emulator>.<game>` ([D71–D74](docs/decisions.md#d71-game-art-comes-from-gametdb-and-libretro-thumbnails-downloaded-only-after-the-user-agrees-2026-12-20)).
- Emulator icons (Dolphin, Cemu) beside the emulator name on game cards and in the game detail.
- The tray's "Open library" ("Abrir biblioteca"), right below "Sync now", opens the desktop app on Games; a second launch raises the open window. The app runs in its own systemd scope, so restarting the daemon never closes it ([D53](docs/decisions.md#d53-the-trays-open-library-starts-the-desktop-app-with-lemusyncgames-2026-11-29)).
- `just install-local` builds this checkout and installs the CLI, the daemon and the desktop app for your user, with backups, and never while an emulator or the app runs.
- `lemusync games alias … --replace`, `games rename-alias <old> <new>`, `games aliases`, and custom game names on this device with `games name <game> <name>` / `games unname <game>` ([D54](docs/decisions.md#d54-custom-game-display-names-are-device-local-config-never-synced-2026-11-29)).
- Dolphin GameCube games are found from Dolphin's own game folders (`Dolphin.ini`), named from their disc headers (ISO, GCM, CISO, RVZ, WIA), and played from LemuSync: one session covers every save file of the game ([D55](docs/decisions.md#d55-dolphin-game-discovery-dolphinini-game-folders-and-a-gamecube-disc-header-reader-2026-11-29), [D59](docs/decisions.md#d59-a-gamecube-game-is-played-as-one-session-over-every-save-file-of-that-game-2026-11-29)).
- Without `[emulators.<id>] exe`, a Flatpak emulator starts with `flatpak run <id>` ([D56](docs/decisions.md#d56-without-exe-a-flatpak-install-launches-with-flatpak-run-id-2026-11-29)).
- Cemu games are named from their saves, and `.wux`/`.wud` and `.wua` game files are found automatically ([D57](docs/decisions.md#d57-cemu-names-from-save-metaxml-wudwux-matched-by-the-product-code-in-sector-0-2026-11-29), [D58](docs/decisions.md#d58-wua-zarchive-titles-read-with-ruzstd-2026-11-29)).
- Play mode (M1b): `lemusync play` takes a lease on the game's save so two devices don't write the same one, with `lease status` and `lease release --force`; a forced double-open becomes a conflict you list with `conflicts` and settle with `resolve`; `accounts create` makes a Cemu account for a player; `kill -9` and network cuts at every journal step leave no corruption.
- Game aliases: `lemusync games alias <game> <alias>` / `games unalias <alias>` or `config set aliases.<alias> <emulator>/<key>`, so `lemusync play botw` works; `games` shows them.
- `lemusync games` lists the games installed on this device with their names; `play` finds a game's path by itself (Cemu's own game folders, or `emulators.<id>.game_dirs`), and `status`, `history`, `conflicts` and `play` show game names next to their ids.
- `lemusync config path|list|get|set|unset` reads and changes `config.toml` from the CLI, keeping comments; managed keys (`repo`, `backend`, `grants`) point to the command that owns them.
- While storage requests are retried, the CLI says "Connection trouble, retrying…" and then "Connection is back." (en/es); the engine sends the same `ConnectionEvent` for the daemon and tray.
- Storage errors are friendly and localized (`backend_offline`, `backend_quota`, `backend_auth`, `backend`), with the redacted provider text on a `Details:` line and in `--json` `error.detail`.
- Synthetic network test suite for SC5: short and long outages and a slow link on upload and download, on top of the cut and lost-response matrices.
- First sync between two PCs through Cloudflare R2 (CLI): both players' Cemu saves on both PCs, with live progress while syncing.
- Project rules (`AGENTS.md`, `docs/rules.md`), documentation set, roadmap and Phase 0 plan.
