# Design system

> **Status:** Partial · **Related:** [rules](../../rules.md) (F1, F2, P5, P6), [brand](brand.md), [navigation](navigation.md), [status-and-notifications](status-and-notifications.md), [i18n](../i18n.md), [testing](../testing.md), [skill: lemusync-ui](../../../.claude/skills/lemusync-ui/SKILL.md) · **Code:** `app/lib/design/`, `app/lib/design/components/game_card.dart` (`artTintIndex`), `app/lib/design/components/game_hero.dart`, `app/lib/design/components/version_timeline.dart`, `brand/tokens.toml`

## Purpose
One visual language that looks identical on every platform (F1), feels instant (F2), and is simple for players while keeping power tools one level deeper (P5).

## Principles
1. **Status first.** The first thing every screen answers: "are my saves safe and in sync?"
2. **Calm, playful, never childish.** Game-flavoured warmth, clean structure.
3. **Progressive disclosure.** Defaults on the surface, power features under "Advanced". Nothing is CLI-only on desktop.
4. **Honest states.** Every async element has loading, empty, error and offline designs. No silent failures.

## Parity
- Built on Flutter's Material widget infrastructure (text input, scrolling, selection, accessibility) with a **fully custom theme**: no stock Material look and no Cupertino widgets.
- **Bundled fonts**, never system fonts, so metrics match everywhere: Space Grotesk, Inter and JetBrains Mono, all OFL-licensed ([brand §Type](brand.md#type-space-size-shape-opacity-motion)).
- One icon set, bundled (Lucide, through `LsIcons`), used across the app. The tray uses the brand mark ([brand §Mark](brand.md#mark)).
- Allowed per-platform differences are listed in [rules F1](../../rules.md#f1-same-look-on-every-platform).

## Tokens
All values live in `brand/tokens.toml` and are generated into `app/lib/design/tokens/` ([brand §Pipeline](brand.md#pipeline)). Widgets never hard-code colors, sizes or durations.

| Group | Contents |
|---|---|
| Color | Semantic roles per theme (light, dark, two high-contrast sets), WCAG 2.2 AA contrast minimum: [brand §Palette](brand.md#palette). Includes the art tints `artTint1`–`artTint6` and `onArtTint` ([D76](../../decisions.md#d76-a-card-without-art-shows-its-title-on-one-of-six-tints-2026-12-20)) |
| Type | One scale (display → caption) built from the bundled fonts. Respects OS text scaling up to 200% |
| Space | 4 px scale |
| Shape | Radius scale |
| Motion | Durations 100/200/300 ms, standard easing curves. Respects OS "reduce motion" |
| Elevation | Surface levels (sunken, base, raised) plus the bevel, no shadows |
| Size | Touch target, icon sizes, bevel, focus ring, ring stroke, mark, size-class breakpoints (`breakpointMedium` 600, `breakpointExpanded` 1200 dp) and navigation widths (`railWidth` 80, `sidebarWidth` 240 dp), the widest a game card grows (`cardMaxWidth` 280 dp). `lsTheme` also styles `NavigationBar` and `NavigationRail` from tokens: sunken surface, accent indicator, bolder selected label |
| Opacity | Pressed, hover, disabled |

## Brand
- **Name:** LemuSync (lemur + emu + sync).
- **Direction:** a ring-tailed lemur whose striped tail curls into a sync loop. The rings double as the sync/progress motif in the app icon, tray glyph and progress ring. Art and palette: [brand](brand.md); the mark is iterated through `brand/mark/` ([brand §Mark](brand.md#mark)).

## Components
The inventory grows with the code. Each component gets a widget test and goldens.

| Component | Purpose |
|---|---|
| `AppShell` (`app/lib/app/app_shell.dart`) | Adaptive container: bottom bar / rail / sidebar ([navigation](navigation.md)) |
| `StatusHero` | Large current status (synced, syncing n changes, attention, offline) |
| `EmulatorMark` | the emulator's bundled icon (`assets/emulators/<profile id>.png`, 256 px, decoded at display size) or the Lucide gamepad when the profile has none; decoration only, excluded from semantics ([D74](../../decisions.md#d74-emulator-icons-are-bundled-app-assets-2026-12-20)) |
| `GameCard` | Game, emulator mark, a 2:1 art image area in the label recess (always reserved; placeholder when there is none, [game-art §UI](game-art.md#ui)), tier badge, last synced, lease state, Play button, selected mark (accent edge, check, `selected` semantics) |
| `GameHero` | Banner at the top of game detail: the game's art under a `surface` scrim with title, emulator mark and actions ([game-art §UI](game-art.md#ui), [D75](../../decisions.md#d75-the-game-page-header-is-a-banner-with-a-scrim-no-blur-2026-12-20)); absent when there is no art |
| `PlayerAvatar`, `DeviceChip` | Who and where. `DeviceChip` is built (icon, name, "This device" in words, wraps at 200%); `PlayerAvatar` is not yet |
| `LeaseBadge` | "In use on Desktop · 2 min"; a stale lease (not live) changes icon and says "(not responding)" in words |
| `ConflictCompare` | Side-by-side heads with metadata and choose action (side by side for exactly two heads from 600 dp, stacked otherwise; optional full-width `footer` slot) |
| `VersionTimeline` | History with restore, newest first, built lazily; the current version is marked; an optional `limit` shows that many rows plus a about half-height faded peek row, never hiding the current version ([D79](../../decisions.md#d79-the-game-menu-and-the-short-history-2026-12-21)). `SliverVersionTimeline` is the sliver form for pages with several timelines; each Restore is labelled with device and time |
| `ConfirmDialog` | The one confirmation of the app; Cancel has the focus first, `destructive` colours the confirm as danger |
| `PathField` | Power-user path input: shows the resolved path, grant state and validation |
| `BackendCard` | Storage provider, health, capabilities |
| `ProgressRing` | Lemur-ring progress, determinate and indeterminate |
| `ActivityList` | Activity timeline: lazy rows of icon, title, game/player, relative time; one semantics node per row |
| `LsBanner`, `Toast`, `EmptyState`, `ErrorState` | Feedback |
| `WizardStep`, `SecretField` | Setup and join flows |

### Code paths
- `app/lib/design/status.dart`: `LsStatus` (same order as `api::StatusState`) with its color role, icon and label.
- `app/lib/design/components/ls_surface.dart`: `LsSurface`, the plastic panel (bevel gradient behind a flat fill, inverted on `sunken` so it reads pressed in; never a non-uniform border with a radius, never a shadow).
- `app/lib/design/components/status_badge.dart`: `StatusBadge`, a face-button dot plus label; `compact` keeps the label for screen readers.
- `app/lib/design/components/progress_ring.dart`, `ring_painter.dart`: `ProgressRing` (determinate or indeterminate; seven tail segments painted by `RingPainter`; determinate lights `floor(value * 7)` segments, at least one when `value > 0`; the indeterminate ring repaints from the controller without rebuilding and stands still under reduced motion).
- `app/lib/design/components/ls_banner.dart`: `LsBanner`, a raised panel with a tone strip, tone icon, message and optional action.
- `app/lib/design/components/empty_state.dart`, `error_state.dart`: `EmptyState` (mark, title, hint, action) and `ErrorState` (icon, title, hint, retry; default label `actionRetry`).
- `app/lib/design/components/wizard_step.dart`, `secret_field.dart`: `WizardStep` (caption "Step n of m", header-semantics title, body, Back as `secondary` and the step verb as `primary`, both `WizardAction(label, onPressed)`; null `onPressed` disables; focus runs body, Back, primary; the same in every size class; Back keeps typed values except secrets, which the step owner clears after its call). `SecretField` (obscured with a Show/Hide toggle of 48 dp; `enableSuggestions`, `autocorrect` and IME learning off, no autofill hints; clears its controller on dispose, a passed-in one too; `newSecret` adds a length-only hint under the field: under 8 characters too short, 8 to 11 okay, 12 or more good, with icon and text, no word lists).
- `app/lib/design/components/status_hero.dart`: `StatusHero`, the Home status panel (face-button dot, or an indeterminate `ProgressRing` while scanning or syncing; headline is the status label, or the upload text, else the download text, while syncing; with both, the detail line adds the download text; optional Sync now; `syncPending` disables the button and relabels it "Starting sync…"). On Home it is bound to live data through `heroFor` in `app/lib/screens/home/status_mapper.dart`.
- `app/lib/design/components/game_card.dart`, `cartridge_border.dart`: `GameCard`, a cartridge (`CartridgeBorder`: `LsShape.radiusSm` top corners, `radiusLg` bottom corners, a grip notch 40 % of the width and `LsSpace.md` deep on the top edge with inner joints rounded at `radiusSm`; the notch is skipped on cards too narrow to fit it; `paint` strokes the `outline` edge line so the shape reads in every theme). Sunken label recess right under the notch for title and emulator (with its `EmulatorMark` at `LsSize.iconSm`; `emulatorId` is the profile id), status dot, optional lease line, last-synced caption, an outlined Play button (accent icon; absent when `onPlay` is null, as in the read-only Games grid of 3b) and three grip ridges at the bottom centre. The bevel is the `LsSurface` gradient clipped to the cartridge shape. The card reserves two title lines and one caption line (scaled with the text size), so every card in a list is equally tall whatever its title or time; titles ellipsize at two lines. An optional `note` (folder icon and muted caption, for example "No game file on this device") lives inside the card under the last-synced line; `reserveNote` keeps that line's room on every card of a grid, and the grid stretches cards to their row so a wrapped note never leaves unequal heights (the grip stays at the bottom). Semantics: the card is one node (a button when `onTap` is set) labelled "title, emulator, status[, lease][, synced when]" and Play stays its own node.
- `app/lib/design/components/version_timeline.dart`, `lease_badge.dart`, `conflict_compare.dart`, `confirm_dialog.dart`: the game-flow components. They take plain, preformatted values (`TimelineVersion`, `CompareHead`, device and age strings), never bridge types. `VersionTimeline` is a lazy list over `SliverVersionTimeline` (give it a bounded height, or use the sliver in a `CustomScrollView`); each row is one semantics node "device, when, size[, Current]" and the current row has a marker and no Restore. `LeaseBadge(device, age, stale)`: lock icon and "In use on {device} · {age}", or a clock icon and "Was in use on … (not responding)" when stale. `ConflictCompare` lays one card per head side by side only for exactly two heads from `LsSize.breakpointMedium`, stacked otherwise, with an optional full-width `footer`; each card is "device, when, size, n files" with its own keep button. `ConfirmDialog.show(...)` returns true only on confirm; it replaced the private apply dialog and the replace confirmation of the account mapping step.
- `app/lib/design/components/activity_list.dart`: `ActivityList(rows)` over plain `ActivityRow(status, icon, title, subtitle, when)` values; `ListView.separated`, so rows are built lazily; each row is one semantics node "title, subtitle, when".
- `app/lib/gallery/`: the design gallery, a second entry point that shows every token (color roles with hex and `onX` samples, type, space, size, shape, opacity, motion, icons, the mark) and every component in every `LsStatus`. Run it with `cd app && flutter run -d linux -t lib/gallery/main.dart` (add `--profile` to check frame times). The app bar switches the four themes and the two languages, and, outside release builds, toggles the performance overlay. The gallery's own headings are developer-facing English and not localised; the components keep their localised strings. It is not part of the shipped app.
- `app/lib/design/design.dart`: barrel export. Test harness: `app/test/support/golden.dart` (`goldenMatrix`).

## Accessibility
Screen-reader semantics on every interactive element. Full keyboard navigation and visible focus on desktop. Touch targets ≥ 48 dp. Text scaling to 200% without clipping. Color is never the only signal (status also uses icon and text).

## Performance
Applies everywhere. Checked in profile mode ([testing](../testing.md)).

| Budget | Target |
|---|---|
| Frame rate | 60 fps everywhere. 120 fps on high-refresh displays |
| UI + raster time per frame | ≤ 8 ms on reference devices (headroom for 120 Hz) |
| Cold start to first frame | ≤ 1 s desktop, ≤ 1.5 s mobile |
| Jank | No frame over budget during navigation, scrolling or status animation in perf tests |

Techniques: `const` widgets; lazy lists; no `saveLayer`-heavy effects (opacity layers, blurs) in scrolling content; `RepaintBoundary` around animated status; status animation driven by the engine's event stream, never polling; images pre-sized and cached.
