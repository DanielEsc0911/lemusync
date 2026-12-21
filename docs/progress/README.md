# Progress

> **Status:** Decided · **Related:** [roadmap](roadmap.md), [rules](../rules.md) (W1, W4), [git-workflow](../specs/git-workflow.md), [release](../specs/release.md#release-checklist), [skill: lemusync-docs](../../.claude/skills/lemusync-docs/SKILL.md) · **Code:** —

## How it works
- **[roadmap.md](roadmap.md):** phases, milestones and exit criteria. It changes only when scope changes.
- **`plans/<name>.md`:** one file per active plan (a whole phase, or one feature inside a phase), in the writing-plans format: goal, global constraints, tasks with checkboxes.
- **Progress is the ticked checkboxes**, committed together with the work they describe.
- **Durable knowledge never lives only in a plan.** Spike results, design changes and new decisions go into specs and `decisions.md` in the same commit (W1).
- **Cleanup:** when every task in a plan is done and merged to `main`, add its user-visible changes to `CHANGELOG.md` `[Unreleased]`, delete the plan file, and remove its board row. Git history keeps the plan.
- **Closed plans are history.** Their command shapes and examples stay as written then (for example `play <emulator> <game>`); the current ones are in the specs.
- **Next plan:** written at the end of the previous phase, once that phase's results are known (no speculative plans, P1).

## Status board
| Plan | Phase | Status | Updated |
|---|---|---|---|
| [phase-0-foundations](plans/phase-0-foundations.md) | 0 | In progress (Tasks 1–5 done; SP7 Linux done; SP6 in progress, Google Drive live done; SP1 in progress, Fedora, Android emulator and CachyOS done; SP3 skipped until an Android device is available; next M1 sync Fedora ↔ CachyOS) | 2026-10-18 |
| [phase-1-first-sync](plans/phase-1-first-sync.md) | 1 | In progress (Tasks 1–17, 17b (S3/R2), 17c (retries) and 17d (only new blobs, live progress) done; Task 18 done: **M1a reached 2026-10-20**; Task 19 (SP8) done 2026-10-20: Cemu accepts LemuSync-written accounts, option c designed; Task 8 Step 8, Task 17b Step 6 and Task 17d Step 7 live runs are the maintainer's) | 2026-10-20 |
| [phase-2-daemon](plans/phase-2-daemon.md) | 2 | In progress (Tasks 1–7, 9, 10, 14, 15 and 16 (budgets) done; Task 8 Step 3 and Task 15 Step 3 are the maintainer's; Task 11 deferred until the UI (D40); Task 12 decided: document portal (D41), spike SP11; Task 13 Linux soak closed 2026-11-29 (D50: 48.8 h longest run with sleep/resume, about 90 h total; Windows and macOS after Task 11); Linux first, D36) | 2026-11-29 |
| [phase-3a-brand](plans/phase-3a-brand.md) | 3 | In progress (Tasks 1–12 done, Task 9 awaiting maintainer review; V-BRAND-2 pending) | 2026-11-01 |
| [phase-3b-shell](plans/phase-3b-shell.md) | 3 | In progress (Tasks 1–11 done, Task 11 awaiting maintainer review) | 2026-11-25 |
| [phase-3c-flows](plans/phase-3c-flows.md) | 3 | In progress (Tasks 1–4 done; Tasks 9–12 done in Phase 4a (D61); Android deltas for Tasks 5–8 and 13 added; Tasks 5–8 and Task 13 Steps 1–4 done; Task 13 Step 5, the maintainer's review, is next) | 2026-12-18 |
| [phase-4a-android-setup](plans/phase-4a-android-setup.md) | 4 | In progress (Tasks 1–14 and Task 15 Step 1 done; Task 15 Steps 2–3 (Dolphin on the AVD, the phone gate) are the maintainer's) | 2026-12-18 |
| [phase-3d-polish](plans/phase-3d-polish.md) | 3 | In progress (Tasks 1–15 done: specs D67–D70; devices read-path + last-seen; ui/notifications config keys; `devices` + `activity` requests + CLI; daemon activity log; daemon honours `notifications.*`; bridge + Dart link calls incl. `doctor`; five-destination shell, shortcuts, theme + language from config; Settings, all seven sections (Storage read-only, no `synced` switch until the daemon sends one); Activity; Devices; Flatpak manifest + AppStream (SP11 build unproven, V-DESK-2/7). Task 16 Steps 1–4 done: Settings theme matrix + section goldens, 3d perf and a11y tests, reduced-motion loading. Next: the maintainer's M3 timing gate (Task 16 Step 5), then merge to main) | 2026-12-19 |
| [game-manage](plans/game-manage.md) | 3 | In progress (Tasks 1–7 done: specs D78–D79, resize fix, short history, banner choice (engine/CLI/bridge), game menu + banner picker, info/rename/aliases dialogs; Task 8 wiring and docs next) | 2026-12-21 |

Status values: Not started · In progress · Blocked (reason) · Done (awaiting cleanup).
