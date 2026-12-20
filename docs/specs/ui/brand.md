# Brand

> **Status:** Partial · **Related:** [rules](../../rules.md) (F1, F2, P6, P7), [design-system](design-system.md), [status-and-notifications](status-and-notifications.md), [decisions](../../decisions.md) (D42) · **Code:** `brand/`, `xtask/src/brand/`, `app/lib/design/`, `app/assets/fonts/`, `app/assets/licenses/`, `crates/daemon/src/platform/icons.rs`

## Purpose
One brand, one source: `brand/` holds the only hand-edited brand values. `cargo xtask brand` regenerates every derived file (Dart tokens, icons, tray pixmaps) from it.

## Direction
90s console hardware, calm and playful, never childish ([design-system §Principles](design-system.md#principles)).
- **Lemur palette:** charcoal for the mask and tail stripes, warm stone-grey fur as console plastic, bone-white rings, amber eyes.
- **Status colors:** the four face-button colors (green, blue, amber, red). A 90s-console lavender is the brand accent; amber is reserved for attention.
- **Surfaces:** plastic panels, a flat tone plus a 1 px two-tone bevel, no shadows. Game cards are cartridge-shaped.
- **Pixel art** is deferred (mascot and empty states only, later). Until then the vector mark fills those places.

## Palette
The primitives (name to hex) live in `brand/tokens.toml` `[palette]`; that file is the source and the generator's contrast check has the final say.

Roles (21, every theme defines all of them; the art tints below are 7 more, Decided, not yet built):

| Role | Meaning | Used for |
|---|---|---|
| `surface` | Base panel | Page and card background |
| `surfaceSunken` | Recessed panel | Inputs, wells, list backgrounds |
| `surfaceRaised` | Raised panel | Cards, dialogs, menus |
| `onSurface` | Primary text | Text and icons on surfaces |
| `onSurfaceMuted` | Secondary text | Captions, hints |
| `outline` | Boundary | Input and outlined-control boundaries (at least 3:1) |
| `bevelLight` | Bevel highlight | Bevel edge of panels, cards and rows, grip ridges (at least 3:1 on every surface, so the edge identifies the component, WCAG 1.4.11) |
| `bevelDark` | Bevel shade | Same as `bevelLight`, the shaded side (at least 3:1 on every surface) |
| `accent` | Brand accent | Primary actions, selection |
| `onAccent` | On accent | Text and icons on `accent` |
| `focus` | Focus ring | Focus ring, drawn outside the control; same primitive as `onSurface` |
| `synced`, `onSynced` | All in sync | Synced status and its content |
| `syncing`, `onSyncing` | Work in progress | Scanning and syncing status |
| `attention`, `onAttention` | Needs the user | Conflicts, foreign leases |
| `danger`, `onDanger` | Failed | Errors, destructive actions |
| `offline`, `onOffline` | Not reachable or paused | Offline and paused status |
| `artTint1`–`artTint6`, `onArtTint` | Calm tinted surfaces and their text | The recess of a game card with no art ([D76](../../decisions.md#d76-a-card-without-art-shows-its-title-on-one-of-six-tints-2026-12-20), [game-art §UI](game-art.md#ui)); `onArtTint` is checked as text on all six; in the high-contrast themes every tint equals `surfaceSunken` |

`brightness` is not a role: it is `dark` for themes whose name starts with `dark`. Themes: `light`, `dark`, `lightHighContrast`, `darkHighContrast`. Flutter sets `MediaQuery.highContrast` only on iOS and Android API 34+ (`dart:ui` `window.dart`, `accessibilityFeatures.highContrast`, Flutter 3.47.6), so desktop gets the HC themes through an in-app theme override planned for Phase 3d ([roadmap](../../progress/roadmap.md#phase-3-flutter-app-desktop); P5: also config and CLI).

Contrast: text pairs at least 4.5:1, non-text UI pairs at least 3:1 (WCAG 2.2 AA). In the high-contrast themes text is at least 7:1 and non-text at least 4.5:1. Accent, danger and the status colors also draw words (text buttons, error text), so they are checked as text on every surface, and as UI on every surface including `surfaceSunken`. `lightHighContrast` uses `bone` for `surfaceSunken` for this reason. `app/test/design/contrast_test.dart` repeats the checks on the generated colors in all four themes.

## Type, space, size, shape, opacity, motion
Groups and their use: [design-system §Tokens](design-system.md#tokens). Values: `brand/tokens.toml`. Families: Space Grotesk (display, headline), Inter (title, body, label, caption), JetBrains Mono (mono); all variable fonts, bundled.

## Mark
Two families, one size rule: the **lemur** (`app`, `appSquare`, `glyph`) for every output above 48 px, and the **controller** (`controller`, `controllerSquare`, `tray-*`) for every output of 48 px or less (`SMALL_MAX` in `targets.rs`; `mark_for_size` maps `app` to `controller` and `appSquare` to `controllerSquare`). The lemur is too detailed for tiny sizes; the controller has few bold shapes and reads at 16 to 24 px.

Lemur anatomy:
- **Badge:** a rounded console face button with a top bevel line.
- **Tail:** an arc that curls around the head into the sync loop, striped with N rings and ending in an arrowhead. The generator draws it.
- **Head** with ears, **face mask**, **amber eyes**.

Controller anatomy: a Super Nintendo-style pad (rounded dog-bone body in `stone-300` with a `charcoal-950` outline, which reads on light and dark panels without a disc); on the left a round thumb-stick cap with black-and-white ring stripes (the tail rings); on the right four round face buttons in a diamond: the left and right ones `amber-500` (the lemur's eyes), top `blue-500`, bottom `red-500`. The tray states use the same pad at full size (it already fills the width of the 24, 32 and 48 px canvas, centered) and show the state by recoloring the four face buttons (colors `btnTop`, `btnBottom`, `btnLeft`, `btnRight`; param `btnR` is the button radius, 20 in the tray; param `hollow` = 1 draws them as rings, stroke only). There is no status dot. Synced keeps the brand colors; syncing is all `blue-500`; paused all `stone-400`; offline four hollow `charcoal-950` rings (a shape cue); attention all `amber-500`; error all `red-500`. Playing (a session on an otherwise synced install) is the synced pad with both eye buttons (`btnLeft`, `btnRight`) `green-500` ("power LED on") and the thumb-stick pushed: the socket (outer ring) stays put and only the cap (the inner circles) leans out of it, squashed along the lean. Params `stickAngle` (lean direction in degrees, 0 = right, -90 = up), `stickPush` (how far the cap moves) and `stickSquash` (cap width along the lean, 1 = round); defaults 0, 0, 1 leave every other mark unchanged; the tray uses -45, 10 and 0.8.

Accessibility: the tray state is shown by button color, plus the hollow shape for offline and the leaning stick cap for playing. Color is never the only signal: the tooltip and the menu text carry the state in words (F1 status model text, [status-and-notifications](status-and-notifications.md#desktop-tray-and-menu-bar)). Known weak spots: paused (`stone-400` on the `stone-300` body) is faint, and in greyscale amber, stone and blue are close.

Compositions:

| Name | Used for | Notes |
|---|---|---|
| `app` | macOS, Windows, Android, Linux, packaging | Inset badge |
| `appSquare` | iOS | Full-bleed and opaque; the OS rounds the corners |
| `glyph` | In-app | No badge, transparent |
| `controller` | Every `app` output at 48 px or less (Android mdpi, macOS 16 and 32, ICO 16 to 48) | Transparent |
| `controllerSquare` | iOS files at 40 px or less | `charcoal-800`, full-bleed and opaque |
| `tray-synced`, `tray-playing`, `tray-syncing`, `tray-paused`, `tray-offline`, `tray-attention`, `tray-error` | Linux tray (macOS and Windows: [status-and-notifications §Desktop tray](status-and-notifications.md#desktop-tray-and-menu-bar)) | The controller with its four buttons recolored (playing also leans the stick cap); no dot, no disc |

The tail is configured by `[tail]` (`cx`, `cy`, `r`, `start_deg`, `sweep_deg`, `width`, `rings`, plus the arrowhead proportions `head_half` and `head_len` as multiples of `width`, defaults 0.9 and 1.4). Any mark may override any of those keys in `[mark.<name>.tail]`; children inherit it through `extends` and override key by key. Tail colors: `ring`, `stripe`, `arrow` (arrowhead, defaults to `stripe`) and optional `tailHalo` (drawn first, `width + 2 * haloWidth` wide; the `haloWidth` param defaults to 0, no halo). Parts can read the derived params `tailCx`, `tailCy`, `tailR`, `tailWidth`, `tailStartX`, `tailStartY`, `tailEndX`, `tailEndY`. Unknown keys, bad tail numbers, a bad `hollow` value and colors outside the palette are errors. Parts may only use `href` to `#id` references and SVGs render without reading any file. Ring count, arc, radii and insets are parameters in `marks.toml` (the badge takes `badgeInset`, `badgeSize` and `badgeRadius`; `appSquare` sets them to 0, 256 and 0). Android adaptive and themed icons are deferred to Phase 4.

Redrawn after maintainer review (2026-11-01): the first lemur was too sharp and the small icons too detailed. The lemur is now soft: round head, round ears with pale insides, rounded oval eye patches, big round amber eyes with a white highlight, a tiny round nose, no chin point and no mouth. Small sizes use the controller. Offline shows its slash in `symbol` (`bone`), which is faint on a white panel; accepted for now. Earlier first drawing: a front-facing ring-tailed lemur. Fur head shaped as a rounded triangle with two round ears (pale inner ears), a white face mask, two dark eye patches slanting down-outward, amber eyes with dark pupils and a dark nose. The badge has a 6 px top bevel line. Status dot is centred at (190, 190) with `dotR` 58 (was 56) and 14 px symbols so it reads at 24 px; the tray tail override is unchanged. On the dark tray disc the dark tail bands vanish into the disc, so the tail reads as light dashes; accepted for now.

## Pipeline
Sources: `brand/tokens.toml`, `brand/mark/parts/*.svg` and `brand/mark/marks.toml`. `cargo xtask brand` validates them (every role in every theme, contrast pairs, no unknown placeholder, safe file names) and writes the outputs.

| Output | What | Mark | px | Format |
|---|---|---|---|---|
| `app/lib/design/tokens/*.g.dart` | Dart tokens | — | — | Dart |
| `brand/out/{app,controller,glyph}.svg` | Composed marks | `app`, `controller`, `glyph` | — | SVG |
| `packaging/icons/lemusync.png` | Linux packaging icon | `app` | 256 | PNG |
| Android `mipmap-*/ic_launcher.png` | Launcher icon | `app` (`controller` at 48) | 48 to 192 | PNG |
| iOS `AppIcon.appiconset/` | App icon set | `appSquare` (`controllerSquare` up to 40) | 20 to 1024 | PNG, opaque |
| macOS `AppIcon.appiconset/` | App icon set | `app` (`controller` at 16, 32) | 16 to 1024 | PNG |
| Windows `app_icon.ico` | App icon | `app` (`controller` at 16 to 48) | 16 to 256 | ICO |
| `app/assets/brand/mark.png` (+ `2.0x`, `3.0x`) | In-app mark | `glyph` | 64, 128, 192 | PNG |
| `crates/daemon/assets/tray/<state>-<px>.argb` | Tray pixmaps | `tray-<state>` | 24, 32, 48 | ARGB32 |

Fonts and icons (vendored, not generated): three variable fonts (Space Grotesk, Inter, JetBrains Mono; OFL 1.1) in `app/assets/fonts/`, with source URLs and SHA-256 in `SOURCES.md`, and `lucide_icons_flutter` 4.0.1 (Lucide 1.60.0; ISC, plus MIT for Feather-derived icons). Licenses ship as assets and are registered in `app/lib/design/licenses.dart`. Measured 2026-11-01: the Linux release bundle grew from 23 MB to 28 MB; `lucide.ttf` (Lucide family, used) is tree-shaken once `LsIcons` is referenced; the package's unused `Lucide100`–`Lucide600` weight fonts (≈ 2.9 MB) always ship; a later trim can vendor `lucide.ttf` from lucide 1.60.0 and drop the package. `app/assets/fonts/SOURCES.md` hashes are verified by `cargo xtask brand --check`.

`cargo xtask brand --check` regenerates in memory and fails on any difference or failed check. It also fails on any hard-coded design literal in `app/lib` outside the generated tokens, and on any Dart file it cannot read. It runs in `just check` and in CI. Binary outputs are compared byte for byte only on the Linux x86_64 CI job (other hosts do not compare them), so colour drift in a tray `.argb` is caught by `brand --check` only there; the daemon's pixel-sampling tests (`platform/icons.rs`: each state's button colours and the hollow offline rings) catch it on every platform.

`cargo xtask brand` writes the seven token files and every mark output above (`xtask/src/brand/{mark,raster,targets}.rs`). `mark.rs` composes a mark: `extends` copies parts, colors and params and the child overrides key by key (a child `parts` replaces the list); a part is an SVG fragment with `{{color.x}}` (palette primitive → `#RRGGBB`) and `{{param.x}}`; every mark also gets the derived `btnFillA` and `btnRing` (from `hollow`); the tail is drawn from `[tail]`. `raster.rs` renders with resvg and encodes PNG, opaque PNG (8-bit RGB), ICO and ARGB32 (A,R,G,B per pixel, straight alpha, the StatusNotifierItem `IconPixmap` layout). `targets.rs` is the hard-coded table; tests check the iOS and macOS rows against their `Contents.json`. The dev profile builds `tiny-skia`, `resvg` and `usvg` at `opt-level = 3` so `--check` is fast. The parts are the redrawn lemur and the controller (Task 5, pending maintainer review). The literal scan (`xtask/src/brand/literals.rs`) reads whole files, so wrapped arguments are caught, and flags four groups: numbers inside `EdgeInsets`, `BorderRadius`, `Radius`, `Size`, `SizedBox`, `BoxConstraints` and `BorderSide` arguments; named design arguments with a number (`fontSize`, `width`, `elevation`, `spacing`, `size` and similar); color literals and `Colors.*` (except `Colors.transparent`), `Curves.*`, `Cubic(`, `Duration(` and alpha/opacity calls; font family strings and `FontWeight.wNNN`. A bare `0` is not a design value. A match whose first line ends in `// brand-literal-ok: <reason>` is exempt.

To iterate: edit the sources, run `cargo xtask brand`, open the PNGs and the gallery, review the goldens, and commit sources and outputs together. Never hand-edit a generated file.

## Verify
- `V-BRAND-1`: resvg output is byte-identical between the maintainer's Fedora PC and GitHub `ubuntu-latest` (first CI run after Task 4 of [phase-3a-brand](../../progress/plans/phase-3a-brand.md)).
- `V-BRAND-2`: KDE Plasma 6 renders the ARGB32 tray pixmaps sharply at 24, 32 and 48 px (Task 10 Step 4 of phase-3a-brand, maintainer); GNOME with AppIndicator later.
- `V-BRAND-3`: Flutter goldens made on Fedora match on `ubuntu-latest` (first CI run after Task 6 of phase-3a-brand).
