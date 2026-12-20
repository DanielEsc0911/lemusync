# Devices

> **Status:** Draft · **Related:** [rules](../../rules.md) (B1, B3, P2), [navigation](navigation.md#destinations), [sync-model](../sync-model.md#leases), [config-and-cli](../config-and-cli.md#commands), [decisions](../../decisions.md#d68-devices-last-seen-is-a-refreshed-field-of-devicerecord-format-2-2026-12-19) · **Code:** `crates/api/src/lib.rs` (`DevicesReport`), `crates/api/src/wire.rs` (`Request::Devices`), `crates/cli/src/devices_cmd.rs`, `crates/engine/src/devices.rs` (`Engine::devices`, `refresh_last_seen`), `crates/engine/src/repo.rs` (`DeviceRecord`, `list_devices`, `refresh_device`), refresh guard in `crates/engine/src/service.rs`, `app/lib/screens/devices/` (`devices_screen.dart`, `devices_controller.dart`), `app/lib/design/components/device_chip.dart`

## Purpose
The Devices destination lists the devices that use this repo and who is playing now. `lemusync devices` shows the same list (P5).

## Read model
- Source: the repo's device records (written on init and join) plus live leases (`Request::LeaseStatus`) for sessions.
- Fields per device: `id`, `name`, `last_seen_ms` (optional), `this_device` (matches the local config), and active sessions (game, player, since) from live leases. A session's `since` is approximate: it is the lease's `renewed_at_ms`, not the true session start.
- `last_seen_ms` is refreshed by the daemon after a successful sync, at most once a minute, with an overwrite write ([D68](../../decisions.md#d68-devices-last-seen-is-a-refreshed-field-of-devicerecord-format-2-2026-12-19)).
- The list is fetched when the screen opens, after an action and when `last_sync_ms` changes; no polling.

## Protocol and CLI (as built)
`Request::Devices` (`{"cmd":"devices"}`) answers `Response::Devices(DevicesReport)`. `lemusync devices --json` prints `{"api_version", "devices": [{"id", "name", "last_seen_ms" (null when unknown), "this_device", "sessions": [{"stream", "player", "game", "since_ms"}]}]}`; this device first, then by name. Human output shows one line per device (last seen in the largest whole unit: `s`, `min`, `h` or `d`; "unknown" without one) and one indented line per session. The request is additive: `api_version` stays 1.

## UI (as built)
- One card per device, this device first (the controller keeps that order), in a column at most 600 dp wide. Each card has a `DeviceChip` (icon and name; this device's chip is filled and the words "This device" sit under the name, so it is not marked by colour alone), "Last seen {relative}" or "Last seen: unknown", and one line per session: "Playing {game} · {player} · {relative}". The game is the name from the Games data the app already holds (stream `emulator/game`, matched ignoring ASCII case), else the key.
- This device's card has "This device's settings", which opens Settings. It is shown only when Settings is in `builtDestinations`; otherwise it is hidden, never dead (F2).
- Fetch: on open, when the connection comes online, on Retry and when `last_sync_ms` changes; never polled and never while offline.
- States: loading text; empty (title, body and the `lemusync devices` line); error (localized title, the daemon's error code and Retry; the raw message is never shown); offline and unsupported states come from the shared connection gate ([app-shell](app-shell.md#connection)), and a cached shell keeps the stale banner.
- Each card reads as one semantics node (name, mark, last seen, sessions); the settings link stays a separate button. Text wraps at 200 %.

## Filters and edge cases
- A `format: 1` record has no `last_seen_ms`: shown as "unknown", not as an error.
- A record that cannot be parsed, or comes from a newer format, is skipped or shown as unknown; it never fails the list.
- A refresh never recreates a missing record and never rewrites an unreadable or newer one.
- A build from before format 2 shows no name for a device running a newer build (its parse rejects `last_seen_ms`); nothing else degrades.
- An expired lease is not a session.
- Offline or no repo: the screen shows the connection states of [app-shell](app-shell.md#connection), with the CLI line `lemusync devices`.
- This device's own settings (name) are shown on this device's row; renaming is out of 3d unless the CLI already supports it.

## Verify
- Two devices on one repo list each other; a live lease shows as a session on its device.
- A refresh updates `last_seen_ms` (the overwrite path), and an old record still reads.

## Open questions
- Whether a device that was not seen for a long time is flagged as stale, and after how long.
