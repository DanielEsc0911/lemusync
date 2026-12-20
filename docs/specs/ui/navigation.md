# Navigation

> **Status:** Draft · **Related:** [rules](../../rules.md) (F3, P5, B2), [design-system](design-system.md), [status-and-notifications](status-and-notifications.md), [players-and-accounts](../players-and-accounts.md), [sync-model](../sync-model.md), [security](../security.md) · **Code:** `app/lib/app/destination.dart`, `app/lib/app/app_shell.dart`, `app/lib/app/shortcuts.dart`, `app/lib/app/deep_link.dart`, `app/linux/runner/my_application.cc`

## Purpose
The single source of truth for where everything is and how every flow goes, the same on every platform (F3).

## Destinations
Same order, names and icons everywhere:

| # | Destination | Holds |
|---|---|---|
| 1 | **Home** | Status hero, active sessions, needs-attention list (conflicts, leases, errors), recent activity |
| 2 | **Games** | Library by emulator/system, from the engine's game catalog (`Engine::games`, the same list as `lemusync games`: name, key, path, where it was found); game detail → Play, history, restore, lease, save states |
| 3 | **Activity** | Timeline of syncs, conflicts, restores, errors; filters |
| 4 | **Devices** | Devices in the repo, last seen, sessions; this device's settings |
| 5 | **Settings** | Players · Storage · Emulators · Notifications · Language · Advanced · About |

**Games search and sort (Decided, [D77](../../decisions.md#d77-games-search-and-sort-are-local-views-the-sort-is-a-device-local-config-key-2026-12-20)).** The Games screen has a `GamesToolbar` (a screen widget, not a design-system component): a search field and a sort menu, both `LsSize.target` tall with labels. Search filters by display name and key as you type and is not saved. Sort is Needs attention first (default), Name or Last synced, saved in `ui.games.sort`. On desktop Ctrl/Cmd+F focuses search and Esc in the field clears it. An empty result shows a message with **Clear search**. Ordering rules, folding and when the order is recomputed are in D77; the CLI equivalent is `games --search` ([config-and-cli](../config-and-cli.md#commands)). On game detail, a game with art shows the [`GameHero` banner](game-art.md#ui).

Destinations appear only once they work end to end (F2); until Phase 3d the desktop app shows Home and Games ([D44](../../decisions.md#d44-destinations-appear-only-once-they-work-end-to-end-2026-11-01)). As of 3b (planned): Home and Games are built. The order of the five stays this table's; a destination is shown from the phase that builds it. This is a staging order, the same on every platform at any build (F3 holds). As built (3d): all five are shown, Home, Games, Activity, Devices, Settings. Phase 3d builds Activity, Devices and Settings in that order, each when its screen works end to end; Shortcuts and the tray item: [app-shell](app-shell.md#destinations-as-built-3b) ([D70](../../decisions.md#d70-activity-devices-and-settings-are-added-in-navigation-order-each-when-built-end-to-end-2026-12-19)). Specs: [activity](activity.md), [devices](devices.md). See [app-shell](app-shell.md#destinations-as-built-3b).

**As built (3d Task 9).** Settings is built and appended to `builtDestinations`, so the shell shows Home, Games, Settings; Ctrl/Cmd+5, Ctrl/Cmd+, and `lemusync://settings` reach it. `SettingsScreen` lists the seven sections in the table's order; a section is a pushed page with Back below 1200 dp and a side pane from it (Players selected by default), and crossing 1200 dp keeps the section. `SettingsSection` and its route table live in `settings_section.dart`; each section is its own page + controller file in `app/lib/screens/settings/`, with no shared settings controller. Built: **Players** (the list is `AppState.players`; Add calls `players_add`, errors shown as the localized text for the daemon's code), **Language** (system / English / Español; writes `ui.language` with `config_set`, then `AppController.refreshUiConfig()` so it applies live), **Notifications** (a master switch and one switch per class, see [status-and-notifications §Notification policy](status-and-notifications.md#notification-policy)), **About** (daemon version from the connection, source address, license; the app version is not shown yet). **Gating and layout:** the section list is always reachable; each page that needs the daemon (Players, Language, Notifications) wraps its own content in `ConnectionGate`, and About works offline (daemon version "Unknown"). Language shows no selection and ignores taps until `ui.language` is read; a failed read shows the coded error with Retry, and a failed write keeps the previous selection. In the side pane the section list is a fixed `LsSize.cardMaxWidth` (280 dp) sidebar (wide enough for "Almacenamiento" on one line), rows have no chevron (the accent edge and check mark the selection) and the pane content is capped at 600 dp, start-aligned; below 1200 dp the list is capped at 600 dp and centred like Home. About's source address is a constant checked by a test against the workspace `Cargo.toml` `repository` (deviation: not read from status). Storage, Emulators and Advanced followed in Tasks 10–11, so no section is a placeholder; a test fails if any shows the old "Coming in this phase" placeholder.

**As built (3d Task 10), Storage.** `storage_page.dart` + `storage_controller.dart`. It reads `config get backend` and shows the provider (S3-compatible, Google Drive, Local folder) and only an allowlist of non-secret fields (`endpoint`, `bucket`, `region`, `root`, `path`); the access key id, client id and anything else in the value are never shown, and no secret is requested or held (B2). Health comes from the daemon's doctor: the page runs it once on open and on "Test connection" and shows success or the localized text of the first failed storage check (`keystore`, `backend`, `repo`) chosen by its error code, with the `lemusync doctor` line; a check `skipped` because another failed is not a cause. **Read only:** `backend.*` is owned by `backend add` and is not settable with `config set` ([config-and-cli](../config-and-cli.md#commands)), so there is no edit path in the UI; the page says so and shows `lemusync backend add …` (P5). Inventing a UI-only write would be a second config surface. **Change provider** is a visible note, not a button: migration arrives in a later version and saves stay where they are (3d decision 5). No storage set up shows "No storage is set up yet."; a failed config read shows the coded error with Retry. Strings: `settingsStorage*` (en + es).

## Adaptive containers
| Size class (width) | Container | Detail views |
|---|---|---|
| Compact (< 600 dp) | Bottom navigation bar | Pushed full screen |
| Medium (600–1199 dp) | Navigation rail | Pushed, or a side pane in landscape |
| Expanded (≥ 1200 dp) | Sidebar with labels | List-detail side pane |

The flow steps are identical in every container. Only the presentation changes.

**As built (3c Task 6).** Resizing across 1200 dp keeps the user on the same game's detail: shrinking with the pane open pushes the detail route and clears the pane; growing with the route open removes it and shows the game in the pane. The grid keeps its scroll and focus when the pane opens or closes. The pane's Close returns focus to the card that opened it, as Back does. The open game's card is marked (`GameCard.selected`: accent edge, a check beside the status, `selected` in semantics).

## Flows
### First run (create)
Welcome (language auto-detected, changeable) → Create or Join → **Storage** (pick provider → details → probe) → **Passphrase** → **Recovery key** (show, confirm saved) → **You** (player name) → **This device** (name, read-only) → **Find emulators** (scan → grant folders) → **Games found** (read-only list) → Initial sync → Home.

The device name is the one `init`/`join` gives; there is no game picking: every save a profile finds is synced ([D49](../../decisions.md#d49-first-run-has-no-game-picking-and-no-device-naming-for-now-2026-11-26)). The desktop app's storage step offers S3-compatible and a local folder; Google Drive appears once its login works in the app ([D47](../../decisions.md#d47-the-apps-first-run-offers-s3-compatible-storage-and-a-local-folder-google-drive-waits-for-its-login-in-the-app-2026-11-26)). Planned in [phase-3c](../../progress/plans/phase-3c-flows.md).

**As built (4a Task 13).** A pushed route (`SetupFlow`, `app/lib/screens/setup/`) over a `SetupController`; nine steps, "Step n of 9": Welcome, Storage, Passphrase, Recovery key, You, This device, Find emulators, Games found, Initial sync. Welcome offers Create and Join. The language follows the OS (V-FLOW-5). Storage lists S3-compatible, plus Local folder only where `FolderPicker.supportsLocalFolder` (not on Android, D64); a failed probe stays there with the text for the daemon's error code, and the CLI line only where there is a terminal (`!needsApply`). Passphrase is typed twice (8 characters minimum). The recovery key is shown once with Copy and an "I saved it" checkbox that enables Next; there is no Back and system Back does nothing there; the controller drops the key when Next is pressed. Secrets (S3 secret, passphrase) go into their call and the field is cleared right after; Back keeps every other value. Find emulators scans, offers one tap per suggested folder (`grant_add`), and for an emulator it did not find "Choose Dolphin's folder" through the picker on Android or "Add a folder" on desktop, then scans again. Initial sync confirms (`confirm_first_sync`) and requests a sync (`sync_now`). The status stream drives the progress hero; on Android it also shows the Apply banner (the same confirmation as Home). Home's not-set-up state has a Set up button and hides its CLI lines when the picker says `needsApply`; a repo with no player shows "Finish setting up", which resumes at You. On Android, Home also offers Finish setting up when a repo has players and the Dolphin folder grant is missing. With a saved grant, Home offers Dolphin setup for completing or reviewing the mapping. Both open Find emulators, then Map accounts and Initial sync. Other interrupted setup resumes from the snapshot only ([V-FLOW-2](../../progress/plans/phase-3c-flows.md#verify)).

### Join existing
Welcome → Join → Storage → Passphrase *or* recovery key → This device (read-only) → Find emulators → **Map accounts** (proposed by name, confirm) → Initial sync (pull) → Home ([D65](../../decisions.md#d65-join-finds-emulators-before-it-maps-accounts-on-every-platform-2026-11-29)).

**As built (4a Task 14).** Join shares the wizard and storage choices with Create. The secret step accepts a passphrase or recovery key and clears the field on submission or when switching. This device shows the name returned by Join. Find emulators runs before mapping, so Android can grant and scan Dolphin's folder first. Map accounts fetches the repo's player list and proposes a player with the account's name or the sole player for Dolphin. Each mapping needs confirmation. When both sides have saves, the app lists the affected games and asks whether to keep or replace local saves. Replacement requires a second confirmation. Initial sync shares Create's progress and Android Apply banner.

### Play (launcher mode)
Games → game → **Play** (as default player; "Play as…" to choose) → pulling (live status) → lease check (if held elsewhere: Wait / Play anyway / Take over if stale) → emulator runs (session status) → on return: uploading → done.

**As built (3c Task 8).** Play shows only when the game is launchable and the platform can launch (not Android, D64) and the app knows a player. **Default-player rule:** with one player, **Play** starts at once as that player; with two or more the button reads **Play as…** and opens a picker (no implicit default; cancelling starts nothing). The card's Play button (grid) follows it. In game detail every stream section has its own **Play** that plays as that stream's player (`PlayerStreamDto.player` is the player name, the value `--as` takes; no picker). A game with no stream yet (never synced here) has Play in the detail header, with the card's rule. The sheet (`PlaySheet`, `screens/flows/play_sheet.dart`) shows pulling, waiting for the lease, emulator running (with Close), uploading, then Done ("Uploaded 2 files, 1.5 MB", or nothing new) or the localized text for the failure code. A question is answered only from a tap: lease (below) or conflict (`ConflictCompare`: **Keep this one** answers `Keep { version }`, the footer **Play this device's copy** answers `Keep { None }`). Closing the sheet on a question answers `Refuse`; closing it while the emulator runs leaves the session alone (the daemon owns it). The session lives in `AppController` (`PlayController`), not in the sheet: Home's session overlay takes over. One session at a time: Play on the same game reopens the running sheet; on another game it shows "Another game is already running" and starts nothing. A failed play shows the line `lemusync play <key> --emu <emulator> --as <player>` (`CommandLine`), hidden on Android. A play that ends after its sheet was closed is never lost: `AppController` keeps the last finished play until the user dismisses it, and Home and Games show it as a banner (the summary, or the localized error) with **Dismiss**; a result the user saw in the sheet leaves no banner. The one-session rule follows the daemon running commands one at a time ([architecture §Process model](../architecture.md), D35).

### Resolve conflict
Notification or Home attention item → **Compare** (heads side by side) → Choose → confirmation → done. The other versions stay in history.

**As built (3c Task 7).** Home's conflict banner gets a **Review** action (always shown while the status has conflicts; with no list yet it reads **Try again** after a failed fetch, shows the localized error inside the banner under its title, and a tap fetches again and opens the flow once it worked): one conflict opens the compare screen, several open a list first (game, emulator, player; a tap opens its compare). Game detail owns the stream action slot: **Resolve** on a conflicted stream, then the caller's actions, in a `Wrap` (no overflow at 390 dp in Spanish). The compare screen (`ResolvePage`) shows `ConflictCompare` (side by side for two heads from 600 dp) → **Keep this one** → confirmation ("The version from {device}, {when}, becomes your save. The other versions stay in history, so you can restore them later."; Cancel has the focus) → busy → done banner with Done. Cancel sends nothing. Errors: localized text by code plus `lemusync conflicts` where there is a terminal. On Android there is no CLI line and the done message points to **Apply** on Home (the folders controller refreshes). The head's `version` is the `keep` argument.

### Lease warning
Notification → game detail with lease info → Wait / Play anyway / Take over (stale only, with confirmation).

**As built (3c Task 8).** Lease question in the play sheet: "Another device has this game", the `LeaseBadge`, then **Wait** (answers at once), **Play anyway** (confirm: two devices will write the same save; destructive, Cancel first) and, only when the lease is stale (`!live`), **Take over** (confirm). In game detail a lease held elsewhere (`!ours`) shows the badge; this device's own lease that stopped renewing (`ours && !live`) shows "Not renewed from this device" and **Release** (confirm, then `lease_release`; a failure shows its localized text in a snackbar). A live own lease shows nothing. On Android the detail shows the lease with Release only (D64): no Play there.

### Change a game's image

Game detail → **Change image** → picker (a dialog from 600 dp, a bottom sheet below) → a candidate, **Upload image…** or **Use automatic** → the picker closes and the Games list refreshes; Cancel or Esc changes nothing. With downloads off the picker says so, links to Settings → Advanced and still offers Upload. See [game-art](game-art.md#ui).

### Restore a version
Games → game → History → version → **Restore** (shows "your current save will be backed up") → confirm → done.

**As built (3c Task 6).** Games → card (tap or Enter) → detail (pushed below 1200 dp, side pane from it) → a section per player, each with its history (newest first, the current version marked) → **Restore** → confirmation ("The version from {device}, {when}, will replace your current save. Your current save will be backed up first.") → busy → done banner and refreshed history. Cancel does nothing. Back (or Close in the pane) returns focus to the card. Errors: localized text by code, plus `lemusync history <game> --emu <emulator> --as <player>` where there is a terminal. On Android the done message points to **Apply** on Home and no CLI line is shown. Details: [app-shell](app-shell.md#destinations-as-built-3b).

### Add emulator or custom path (power)
Settings → Emulators → emulator → Advanced → path override / extra roots / custom profile → validate (shows resolved paths and grants) → save.

**As built (3d Task 11).** Settings → Emulators lists each emulator the scan found with its resolved folder and whether it is inside a grant, plus the granted folders. Per emulator: a folder override (`emulators.<id>.root`) and extra game folders (`emulators.<id>.game_dirs`), typed or picked with the folder picker; each save is validated by the daemon (an invalid path shows its coded error and the CLI line `lemusync config set …`), then the page re-scans and shows the new result. **Add emulator or folder** → folder picker → confirmation ("Give LemuSync access to this folder?", Cancel focused) → `grant add` only on Confirm (B2) → re-scan. An install that needs a grant shows its path once (in the danger colour under "Needs a grant"); section headings use `LsSpace.xl` above them. Custom profiles are not edited in the app yet; they stay data files ([emulator-profiles](../emulator-profiles.md)). Settings → Advanced: theme selector (`ui.theme`, applies live, no dialog), lease lifetime (`leases.ttl_secs`, 120–86400, rejected before the call when out of range) and conflict policy (`conflict_policy`), both through the confirmation (Cancel focused), and a read-only list of every config value sorted by key.

### Storage change
Settings → Storage → edit or test → probe → save. Changing provider means migrating the repo (guided copy, verified, then switch). Provider migration is deferred to its own plan: 3d's Storage page views and tests the backend and edits non-destructive fields ([D70](../../decisions.md#d70-activity-devices-and-settings-are-added-in-navigation-order-each-when-built-end-to-end-2026-12-19)).

## Deep links
`lemusync://` opens Home, a game, a conflict, or a lease. Links **only navigate**. Every action needs an explicit confirmation ([security](../security.md#profiles-deep-links-launching)). Notifications use these links.

As built (Linux desktop, [D53](../../decisions.md#d53-the-trays-open-library-starts-the-desktop-app-with-lemusyncgames-2026-11-29)):

| Link | Opens |
|---|---|
| `lemusync://games` | Games (the tray's "Open library") |
| `lemusync://home` | Home |
| `lemusync://settings` | Settings (the tray's "Open LemuSync", 3d) |
| anything else (other host, a path, a query or fragment, over 256 characters, not a URI) | Home |

- The first launch takes the link as its first argument (passed to Dart as an entrypoint argument) and opens on that destination.
- A later launch raises the running window **and** switches it to the link's destination. The runner sets `G_APPLICATION_HANDLES_COMMAND_LINE`, so a second process forwards its arguments over D-Bus to the primary's `command_line` handler and exits; the primary presents its window and sends the first argument to Dart on the `lemusync/link` `MethodChannel` (method `open`, a string). A launch without arguments only raises the window. A link that arrives before Dart listens on the channel (the window is still starting) is dropped: that second launch only raises the window.
- The mapping is one pure function, `destinationForLink` in `app/lib/app/deep_link.dart`; the runner forwards the raw argument and never interprets it.

## Desktop extras
- Keyboard shortcuts (⌘/Ctrl+1–5 for destinations, ⌘/Ctrl+, for Settings, ⌘/Ctrl+R to sync now).
- As built in 3b (Linux): Ctrl/Cmd+1 and 2 (the visible destinations), Ctrl/Cmd+R (sync now, only when the daemon is online, otherwise nothing happens), one window per user (a second launch raises the first) and a 360 x 480 dp minimum window. Ctrl/Cmd+, waits for Settings (3d).
- The tray's "Open library" starts the app with `lemusync://games` ([status-and-notifications](status-and-notifications.md#desktop-tray-and-menu-bar), [Deep links](#deep-links)). Linux only until the Windows and macOS trays exist (Phase 2 Task 11).
- Closing the window quits the app only. The tray belongs to the daemon ([D35](../../decisions.md)), so the sync and the tray keep running; there is no close-to-tray in the app.
- The tray menu mirrors Home's quick actions ([status-and-notifications](status-and-notifications.md#desktop-tray-and-menu-bar)).

## Verify
- **V-LIB-3** A second launch's link reaches the running window and raises it on KDE Plasma Wayland (focus-stealing prevention may only flash the task bar entry without an activation token). Checked in the library plan's Task 5 on the maintainer's PC.
