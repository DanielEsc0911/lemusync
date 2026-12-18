# Phase 4a, Android: set up and sync from the app

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking. Also follow the project skills: `lemusync-feature` (always), `lemusync-docs` (every task), `lemusync-security` (Tasks 2–8: secrets, file writes, IPC, untrusted names), `lemusync-emulator-profile` (Task 3), `lemusync-ui` (Tasks 10–14).

**Goal:** On an Android phone, a user installs the APK, joins their existing LemuSync repo from the app (S3-compatible storage, passphrase or recovery key), picks Dolphin's folder, and syncs GameCube saves both ways. The maintainer's acceptance case: the Twilight Princess save (stream `01-gz2e-gczelda2`, already synced from the Fedora PC) appears in Dolphin on the phone, and a save made on the phone reaches the PC. The same setup screens serve the desktop app (3c Tasks 9–12 are done here). First Phase 4 plan ([roadmap](../roadmap.md#phase-4-android)), pulled forward by the maintainer (D61).

**Architecture:** The engine already runs as a service behind one protocol (`Request`/`Response`/`Event`, `crates/api/src/wire.rs`), and the app already speaks it through `crates/bridge/src/link/`. On Android the app process **hosts that service itself**: the bridge opens the engine with Android locations, starts `Service` with its watcher and scheduler off, and serves it on a Unix socket in the app's private files folder with the same connection loop the daemon uses (moved to a new crate `lemusync-host`). The Dart side and the `link` module are unchanged; Android only changes where `Link::default_socket()` points (D62). Dolphin for Android keeps its data in its own app folder, which other apps reach only through the Storage Access Framework (SAF). The engine never touches SAF. It works on a **mirror** of the save subtree in app-private storage. Before each save request the host **pulls** the emulator's changes into the mirror. The engine's writes reach Dolphin's folder only through **Apply**, a separate step the user confirms after closing Dolphin, and only for files Dolphin has not changed since (D63). Kotlin supplies two small objects through UniFFI foreign traits: the keystore-backed secret store and the SAF tree.

**Tech Stack:** Rust 1.99.0, UniFFI 0.32.2 (foreign traits: `#[uniffi::export(with_foreign)]`), FRB 2.13.0, Flutter 3.47.6, Kotlin with the Android SDK only (`DocumentsContract`, `AndroidKeyStore`, `MethodChannel`). No new Rust, Gradle or Dart packages except `file_selector` (D48, desktop folder picker). No `async_trait` (not in the workspace). NDK 28.2.13676358, JDK 21, Rust targets `aarch64-linux-android`, `armv7-linux-androideabi`, `x86_64-linux-android` (installed).

**Spec:** [platforms/android](../../specs/platforms/android.md); [architecture](../../specs/architecture.md) §Layers, §Process model, §Bridge; [emulator-profiles](../../specs/emulator-profiles.md); [players-and-accounts](../../specs/players-and-accounts.md) §Discovery, §Emulators without accounts; [security](../../specs/security.md) §Credentials, §File-system confinement, §Local IPC; [reliability](../../specs/reliability.md) (I4 atomic writes); [navigation](../../specs/ui/navigation.md) §First run, §Join existing; [app-shell](../../specs/ui/app-shell.md); [phase-3c-flows](phase-3c-flows.md) Tasks 9–12 (their text holds, this plan adds the Android deltas). Read only the sections a task names.

## Decisions (Task 1 logs them; the maintainer asked for unattended work, so each is taken as proposed)

- **D61 Android setup comes before the rest of 3c and M3.** 3c's setup tasks (9–12) run in this plan with Android deltas; 3c Tasks 5–8 and 13 stay in 3c. The maintainer wants saves on a phone, and a phone has no CLI, so setup from the app is the one flow Android cannot do without.
- **D62 On Android the app hosts the engine service on an app-private socket.** `<filesDir>/run/daemon.sock` through `lemusync_ipc::Server::bind` (directory `0700`, socket `0600`, peer-UID check), the same protocol and `link` client as desktop: no second UI code path (P1, F3). Not a network port (B2). The service runs with its folder watcher, process poller and scheduled syncs off (`ServiceConfig.background = false`): every sync is a request, so every sync passes the mirror hooks.
- **D63 Android reaches an emulator's folder through SAF via a private mirror; writes into that folder need the user's Apply.** The engine sees plain paths (`<filesDir>/trees/<emulator>/`); only the profile's `mirror` subtrees are copied. **Pull** (folder → mirror) runs before every request that reads or writes saves; it never writes the folder. **Apply** (mirror → folder) runs only from an explicit user action that first says "Close Dolphin first" (Android cannot see whether Dolphin runs). It writes a file only if the folder's copy still has the baseline's bytes, through a journaled temp-then-replace, and never deletes in the folder in this phase. A file Dolphin changed while the mirror also holds a newer engine version keeps Dolphin's bytes; both versions are first copied to `<filesDir>/data/mirror-backup/<ms>/` and the report lists the path ("kept Dolphin's save"). The other version is in the remote history (claim to test: Task 8 Step 1), so nothing is lost; making this a real conflict is Phase 4b. A `SaveFs` rewrite of the engine is rejected for now: SAF I/O would touch a dozen engine modules (P1).
- **D64 Scope of the first Android build.** S3-compatible storage only in the Android Storage step (a local folder needs SAF for the repo; Google Drive needs its login in the app, D47). Dolphin GameCube only (`[platforms.android]` in `dolphin.toml`). Sync runs while the app is open: on start, on resume and from **Sync now**. No foreground service, WorkManager, launching or process detection yet (Phase 4b). Home's not-set-up state hides its CLI lines on Android (there is no CLI there).
- **D65 Join finds emulators before it maps accounts, on every platform.** The accounts to map come from the scan, and on Android the scan sees Dolphin only after its folder is chosen. Dolphin's implicit account (`main`, D51) is mapped like any other. navigation §Join existing changes to: Welcome → Join → Storage → Passphrase or recovery key → This device → Find emulators → Map accounts → Initial sync → Home (F3).

## Global constraints

- Everything in 3c's Global constraints holds (tokens only, every write asks first, errors are values, secrets cleared, P6 strings in both ARB files plus `cargo xtask i18n-check`, goldens on Linux, `just check` green before each commit).
- **Never touch the maintainer's data.** Tests use temp dirs, `LEMUSYNC_TEST_ROOT` and fakes. No task runs against `~/.config/lemusync`, the real socket, the real R2 bucket or the real keyring.
- **No behaviour change on desktop** except the setup flows and the Join order (D65). Task 2 moves the daemon's serve tests verbatim; only import paths change.
- **Agents do not edit `docs/progress/README.md`** (the coordinator updates the board row). They tick their own task's boxes in this file (and in 3c where a task says so).
- **W5:** Conventional Commits; the author is the human; add the `Co-Authored-By:` trailer; no session links.
- Toolchain: `export PATH="$HOME/.cargo/bin:$HOME/development/flutter/bin:$PATH"`; `ANDROID_HOME=$HOME/Android/Sdk`.

## File map

| Path | Responsibility | Task |
|---|---|---|
| `docs/decisions.md`, `docs/specs/platforms/android.md`, `docs/specs/architecture.md`, `docs/specs/ui/navigation.md`, `phase-3c-flows.md` (Order note, Task 12 order) | D61–D65, Android as built | 1, each task |
| `crates/host/` (new, `lemusync-host`) | `serve.rs`: the connection loop and `play` frames moved from `crates/daemon/src/run.rs`; `mirror/` (Tasks 5, 6) | 2, 5, 6 |
| `xtask/src/layers.rs` | `lemusync-host` → api, engine, ipc; daemon and bridge may also depend on host | 2 |
| `crates/engine/src/service.rs` | `ServiceConfig.background` | 4 |
| `crates/core/src/profile.rs`, `crates/engine/src/{profiles,locations}.rs`, `profiles/dolphin.toml` | `PLATFORM` key, `{tree}` var, `mirror` list, `Locations::android` | 3 |
| `crates/bridge/src/host/{secrets,tree,start}.rs`, `crates/bridge/src/native.rs`, `crates/bridge/src/api/host.rs`, `crates/bridge/src/link/mod.rs` | Foreign-trait adapters, `host_start`, `host_add_tree`, Apply for Dart, hosted socket path | 7, 8 |
| `app/android/app/src/main/kotlin/io/github/danielesc0911/lemusync/{KeystoreSecrets,SafTree,TreePicker,MainActivity}.kt` | Kotlin side | 9 |
| `crates/bridge/src/link/setup.rs`, `link/model.rs`, `api/daemon.rs`, `app/lib/app/daemon_link.dart`, fake | 3c Task 9 | 10 |
| `app/lib/app/{folder_picker,folders}.dart`, Home banner | Folder picking and Apply in Dart | 11 |
| `app/lib/design/components/{wizard_step,secret_field}.dart` | 3c Task 10 | 12 |
| `app/lib/screens/setup/*` | 3c Tasks 11–12 + Android deltas | 13, 14 |

## Order

1 → 2 → (3 ∥ 4 ∥ 5) → 6 → 7 → 8 → 9. 10 after 2. 11 after 8, 9 and 10. 12 after 10. 13 after 11 and 12. 14 after 13. 15 last (gate). One commit per task.

---

### Task 1: decisions, specs, plan

- [x] **Step 1:** add D61–D65 to `docs/decisions.md` (text above, dated 2026-11-29). android.md gains §Engine host (D62), §Folder access (D63; the "users must switch the emulator to a public folder" line now applies only to emulators without a documents provider) and §First build scope (D64). architecture §Layers gets the `host` row and §Process model's Android row points to D62. navigation §Join existing takes D65's order. 3c's Order section notes that Tasks 9–12 run in this plan (D61), and 3c Task 12's flow line takes D65's order. Board row. New Verify items in android.md: **V-AND-6** an app can bind a Unix socket in its files dir under SELinux; **V-AND-7** Dolphin for Android exposes its user folder through a documents provider that `ACTION_OPEN_DOCUMENT_TREE` can grant, with create, delete and rename; **V-AND-8** Dolphin for Android's default GameCube slot A is a GCI folder at `GC/<region>/Card A` in that user folder; **V-AND-9** reconcile time for Dolphin's `GC` subtree over SAF (budget 1 s unchanged); **V-AND-10** Dolphin's provider updates `COLUMN_LAST_MODIFIED` on every save write; **V-AND-11** the engine and bridge build for the three Android targets with the host (Task 8).
- [x] **Step 2:** `cargo xtask docs-check`; **commit** `docs(android): plan the first Android build`.

### Task 2: `lemusync-host`, the shared serve loop

**Files:** create `crates/host/{Cargo.toml,src/lib.rs,src/serve.rs}` (workspace member, lints as the other crates, `unsafe_code` forbidden); move `serve`, `connection`, `play` and their tests out of `crates/daemon/src/run.rs`; daemon depends on host; `xtask/src/layers.rs`; architecture §Layers.

**Interface:**

```rust
pub type HookFuture<'a> = std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send + 'a>>;
/// Runs around requests that read or write saves (`touches_saves`). Never fails a request: log instead.
pub trait Hooks: Send + Sync {
    fn before<'a>(&'a self, req: &'a Request) -> HookFuture<'a>;
    fn after<'a>(&'a self, req: &'a Request) -> HookFuture<'a>;
}
pub struct NoHooks; // the daemon's
/// `sync`, `restore`, `resolve`, `scan`, `accounts_map`, `accounts_recover`, `accounts_create`, `confirm_first_sync`, `join`, `grant_add`: true. Everything else false (status, pause, resume, subscribe, shutdown, games, history, play, …).
pub fn touches_saves(req: &Request) -> bool;
pub async fn serve(server: Server, handle: ServiceHandle, hooks: Arc<dyn Hooks>, quit: mpsc::Sender<()>);
```

Check the real `Request` variant names in `crates/api/src/wire.rs` and list them in `touches_saves` exhaustively (a `match` with no `_` arm, so a new variant forces a choice). `play` gets no hooks (D64: nothing is launched on Android).

- [x] **Step 1: failing tests** in `crates/host`: a counting `Hooks` sees `before` then `after` once for a `sync` request and none for `status`, `games` or `subscribe`; the moved daemon tests pass with only their imports changed.
- [x] **Step 2–4:** FAIL, move and implement, `cargo test -p lemusync-host -p lemusync-daemon`, `cargo xtask layers`, `just check`.
- [x] **Step 5:** docs; tick. **Commit** `refactor(host): move the daemon's serve loop into lemusync-host`.

### Task 3: Android locations and profile platform

**Files:** `crates/core/src/profile.rs`, `crates/engine/src/profiles.rs`, `crates/engine/src/locations.rs`, `profiles/dolphin.toml`, emulator-profiles spec.

- `profile.rs`: `ALLOWED_VARS` becomes `[&str; 9]` with `tree`. `Platform` gains `mirror: Vec<String>` (default empty), validated: every entry relative, `/`-separated, no `..`, no empty or `.` component, no `\`, no NUL. `pub const PLATFORM: &str` is `"android"` on `target_os = "android"` and `"linux"` everywhere else, with a comment saying that macOS and Windows still read the `linux` table, as they do today (their tables come with their SP7 pass).
- `profiles.rs`: every `platforms.get("linux")` goes through one internal `fn platform_for(profile, key)`; public functions use `PLATFORM`, tests call the `_for(key)` variants so the Android table is tested on Linux. `vars` inserts `tree` = `loc.trees_dir.join(&profile.id)` **only when that directory exists**; otherwise a `{tree}` root fails to expand and is skipped like a missing `exe_dir`.
- `locations.rs`: `pub trees_dir: Option<PathBuf>` (None from `from_os` and `under`). `Locations::android(files_dir: &Path)`: config `files/config/lemusync`, data `files/data/lemusync`, home `files/home`, xdg dirs under that home, flatpak empty, `trees_dir: Some(files/trees)`. Every path stays under `files_dir`.
- `dolphin.toml`:

```toml
[platforms.android]
# Dolphin for Android's user folder, reached through its documents provider (V-AND-7, V-AND-8).
roots = ["{tree}"]
# Only the memory card folders are mirrored; Dolphin.ini is never written back (D63).
mirror = ["GC"]
```

No `config_roots` on Android: Dolphin's game folders there are content URIs, so game discovery is skipped (D64).

- [x] **Step 1: failing tests:** `mirror` rejects `../x`, `/x`, `a//b`, `a\b`, `""`; `{tree}` expands for `dolphin` when `files/trees/dolphin` exists and the root is skipped when it doesn't; the Android Dolphin table finds the install and a stream for `GC/USA/Card A/01-GZ2E-gczelda2.gci`; `Locations::android` puts nothing outside `files_dir`; every existing profile test passes unchanged.
- [x] **Step 2–4:** FAIL, implement, `cargo test -p lemusync-core -p lemusync-engine`, `just check`.
- [x] **Step 5:** docs; tick. **Commit** `feat(engine): resolve emulator folders on Android`.

### Task 4: a service with no background work

**Files:** `crates/engine/src/service.rs`, architecture §Process model.

`ServiceConfig` gains `pub background: bool` (default `true`). `false` means: no `SaveWatcher`, no process poller, no scheduled rescans or quiet-period syncs; requests, `status`, `pause`, `resume`, `subscribe` and events work as before.

- [x] **Step 1: failing tests:** with `background: false`, writing into a granted save folder and advancing paused time past `quiet` and the rescan interval starts no sync (no `StatusChanged` to syncing, no new version); a `sync` request still syncs; `background: true` is unchanged (existing tests).
- [x] **Step 2–4:** FAIL, implement, `cargo test -p lemusync-engine`, `just check`.
- [x] **Step 5:** docs; tick. **Commit** `feat(engine): let the service run without background work`.

### Task 5: the tree mirror, pull and apply

**Files:** `crates/host/src/mirror/{mod.rs,tree.rs,baseline.rs,fake.rs}`, android.md §Folder access as built.

**Interfaces:**

```rust
pub struct Entry { pub path: String /* relative, '/'-separated */, pub size: u64, pub mtime_ms: i64 }
/// The emulator's folder (SAF in Kotlin, Task 9). Every returned path is untrusted.
pub trait TreeFs: Send + Sync {
    fn list(&self, rel: &str) -> io::Result<Vec<Entry>>;        // files under rel, recursive; missing rel → Ok(vec![])
    fn read(&self, rel: &str) -> io::Result<Vec<u8>>;
    fn write_new(&self, rel: &str, bytes: &[u8]) -> io::Result<()>; // creates parents; Err(AlreadyExists) if rel exists
    fn replace(&self, tmp: &str, target: &str) -> io::Result<()>;   // delete target if present, rename tmp to target's name
    fn delete(&self, rel: &str) -> io::Result<()>;                   // idempotent; used only for temp files
}
pub struct Mirror { /* tree: Arc<dyn TreeFs>, mirror_dir, scope: Vec<String>, state_dir */ }
pub struct Report { pub pulled: Vec<String>, pub pending: Vec<String>, pub applied: Vec<String>, pub kept_emulator: Vec<String> }
impl Mirror {
    pub fn pull(&self) -> io::Result<Report>;    // folder → mirror; never writes the folder
    pub fn pending(&self) -> io::Result<Vec<String>>; // mirror files differing from the baseline
    pub fn apply(&self) -> io::Result<Report>;   // mirror → folder, only where the folder still has the baseline bytes
}
```

Baseline: per path `{size, mtime_ms, sha256}` of the folder's file as last seen, written with `fsx::write_atomic` to `state_dir/baseline.json` after a run, one record updated per path that succeeded (a failed path keeps its old record).

**Pull,** per path in scope (union of baseline, mirror and folder; skip `.lemusync-*.tmp`):
- **No baseline file yet** (first run, or a lost baseline): copy every folder file into the mirror (`fsx::write_atomic`), overwriting; record the baseline; never push. Mirror files the folder doesn't have are left alone and logged.
- Folder changed (sha256 differs from baseline; **always hash the folder side** until V-AND-10 says mtimes can be trusted; GC cards are small), mirror equals baseline → copy into the mirror.
- Folder changed and mirror changed: equal bytes → baseline only. Different → copy both to `data/mirror-backup/<ms>/<path>.{emulator,mirror}`, then the folder's bytes into the mirror; path in `kept_emulator` (D63).
- Folder deleted the file, mirror equals baseline → delete from the mirror. Mirror changed → keep the mirror's file, drop the baseline record (it becomes pending).
- **Apply,** per pending path: read the folder's file again; its sha256 must equal the baseline's (or the file must be absent with no baseline record), else skip it (it is pulled next time). Then the journaled replace (Task 6). A mirror-deleted file is **not** deleted in the folder (this phase); it stays pending and logged.

**Untrusted input:** every `Entry.path` is checked component by component (no leading `/`, no `..`, `.`, empty, `\` or NUL) and must sit under a scope entry, else skipped and logged. Caps: 10 000 entries per `list`, 64 MiB per file (the profile's `max_file_mb` if smaller); over a cap → that path or that run fails with an error, never a partial baseline. Mirror paths are confined with `fsx::ensure_no_symlinks`.

- [x] **Step 1: failing tests** with an in-memory `FakeTree`: first run pulls everything and leaves no pending; each pull row; `kept_emulator` writes both backups; apply writes only where the folder still has the baseline bytes; apply never deletes; a hostile entry (`../x`, `/x`, `a\b`, outside scope) is skipped; caps; same-size, same-mtime but different bytes is still pulled (the always-hash rule).
- [x] **Step 2–4:** FAIL, implement, `cargo test -p lemusync-host`, `just check`.
- [x] **Step 5:** docs; tick. **Commit** `feat(host): mirror an emulator folder reached through SAF`.

### Task 6: journaled apply and recovery

**Files:** `crates/host/src/mirror/journal.rs`, `mirror/mod.rs`.

Apply per file: (1) write the journal `{tmp, target, sha256}` with `fsx::write_atomic` **before** `write_new`; (2) `write_new(tmp)`; (3) `replace(tmp, target)`; (4) update the baseline record; (5) remove the journal. `recover()` runs at the start of `pull` and `apply` whenever a journal exists: if the folder has `tmp` with the journal's sha256 → `replace` (finish); if `tmp` is missing or partial → `delete(tmp)` and leave the target (roll back); then delete every `.lemusync-*.tmp` in scope that no journal names. `write_new` errors when the name exists (Kotlin must check that the provider didn't rename, Task 9).

- [x] **Step 1: failing tests** with fault injection after each of steps 1–4: after `recover`, the target is the old or the new bytes, never missing, and no temp file remains; a stray temp file is removed; a provider that renames on create (`write_new` reports `AlreadyExists`) leaves the target untouched.
- [x] **Step 2–4:** FAIL, implement, `cargo test -p lemusync-host`, `just check`.
- [x] **Step 5:** docs; tick. **Commit** `feat(host): recover an interrupted write into the emulator folder`.

### Task 7: foreign-trait adapters in the bridge

**Files:** `crates/bridge/src/host/{mod.rs,secrets.rs,tree.rs}`, `crates/bridge/Cargo.toml` (+ `lemusync-host`), `xtask/src/layers.rs` (bridge may use host).

```rust
#[derive(Debug, thiserror::Error, uniffi::Error)] pub enum ForeignError { #[error("{0}")] Failed(String) }
#[uniffi::export(with_foreign)]
pub trait ForeignSecrets: Send + Sync {
    fn get(&self, name: String) -> Result<Option<String>, ForeignError>; // decrypt failure is Err, never Ok(None)
    fn set(&self, name: String, value: String) -> Result<(), ForeignError>;
    fn delete(&self, name: String) -> Result<(), ForeignError>;
}
#[uniffi::export(with_foreign)]
pub trait ForeignTree: Send + Sync { /* TreeFs's five calls; paths String, bytes Vec<u8>; ForeignError with a kind for AlreadyExists/NotFound */ }
```

`SecretsAdapter: lemusync_engine::SecretStore` (values into `Zeroizing`, any `Err` → `EngineError::Secrets`) and `TreeAdapter: lemusync_host::TreeFs`. Use `thiserror` only if the bridge already has it; else implement `Display`/`Error` by hand.

- [x] **Step 1: failing tests:** a Rust in-memory `ForeignSecrets` round-trips a secret; a `get` error stays an error through the adapter; no secret value in any `Debug` output; the tree adapter maps `AlreadyExists` and `NotFound` to the right `io::ErrorKind`.
- [x] **Step 2–4:** FAIL, implement, `cargo test -p lemusync-bridge`, `cargo xtask layers`, `just check`.
- [x] **Step 5:** docs; tick. **Commit** `feat(bridge): adapt Kotlin's secret store and folder tree`.

### Task 8: the Android engine host

**Files:** `crates/bridge/src/host/start.rs`, `crates/bridge/src/native.rs`, `crates/bridge/src/api/host.rs` (FRB), `crates/bridge/src/link/mod.rs`, architecture §Bridge, android.md §Engine host.

```rust
#[uniffi::export] pub fn host_start(files_dir: String, secrets: Arc<dyn ForeignSecrets>, trees: HashMap<String, Arc<dyn ForeignTree>>) -> Result<(), HostError>;
#[uniffi::export] pub fn host_add_tree(emulator: String, tree: Arc<dyn ForeignTree>) -> Result<(), HostError>;
// FRB, for Dart (app/lib/bridge after codegen):
pub async fn folders_pending() -> Result<Vec<String> /* game-facing names only, no paths */, HostErrorDto>;
pub async fn folders_apply() -> Result<FoldersReport, HostErrorDto>; // counts: applied, skipped, kept_emulator
```

No `cfg(target_os = "android")` on this logic, so it runs in Linux tests. `host_start` is idempotent (second call: `Ok`, nothing new). It builds `Locations::android`, sets `EngineEnv { secrets: SecretsAdapter, processes: FakeProbe-equivalent that reports nothing, .. }` (never `os_secrets()`), opens the engine, runs `recover` + `pull` for every tree, binds `<files_dir>/run/daemon.sock`, spawns `Service` with `ServiceConfig { background: false, ..Default }` and `lemusync_host::serve` on `link::runtime()`. Its `Hooks` run `pull` for every tree in `before` and nothing in `after`, all under one `tokio::sync::Mutex` (blocking work in `spawn_blocking`); `folders_apply` takes the same mutex. `host_add_tree` stores the tree, creates `files/trees/<emulator>`, runs `pull`, then calls the engine's `grant_add` for that mirror dir (the user picked the folder: B2) through the service handle. The Dart flow scans afterwards. The mirror dir is app-private: check that `grant_add` accepts it as is (canonical path, no symlink). A `static HOSTED: OnceLock<PathBuf>` in `link/mod.rs` is set by `host_start`; `Link::default_socket()` returns it when set, else the desktop default. `HostError` codes: `engine_locked`, `bind_failed`, `config`, `secrets`, `tree`.

- [x] **Step 1: failing tests** (Linux, temp dir, in-memory secrets and `FakeTree` holding `GC/USA/Card A/01-GZ2E-gczelda2.gci`): `host_start`, then a link `status` call through `Link::default_socket()` answers; `host_add_tree("dolphin", …)` then a `scan` request reports a Dolphin install and its implicit account; a `sync` request pulls first (the fake tree sees `list`/`read`) and never writes the tree; `folders_pending` lists a file after a restore into the mirror, `folders_apply` writes it and clears pending; a second `host_start` is a no-op. **D63 claim:** after a `kept_emulator` case, the replaced engine version is still listed by `history` (it came from the remote).
- [x] **Step 2–4:** FAIL, implement, `cargo test -p lemusync-bridge`, `cargo xtask layers`, `just check`.
- [x] **Step 5:** run FRB codegen in `app/` (`flutter_rust_bridge_codegen generate`, then `just fmt`, no diff on a second run); regenerate the Kotlin bindings (architecture §Bridge command) into `app/android/app/src/main/kotlin/uniffi/lemusync/`; `cargo build -p lemusync-bridge --release --target aarch64-linux-android` and `--target x86_64-linux-android` with the NDK linker (as `app/hook/build.dart` sets it, or through `cd app && flutter build apk --debug --target-platform android-arm64`) **must pass** (V-AND-11: record the result in android.md); docs; tick. **Commit** `feat(bridge): host the engine in the Android app`.

### Task 9: Kotlin glue

**Files:** `KeystoreSecrets.kt` (`ForeignSecrets`: AES-256-GCM key in `AndroidKeyStore`, alias `lemusync-secrets`, non-exportable; each value encrypted with a fresh IV into `noBackupFilesDir/secrets/<sha256 hex of name>`, temp file + rename; a decrypt or keystore failure **throws** `ForeignError`, never returns null), `SafTree.kt` (`ForeignTree` over `DocumentsContract` for one persisted tree URI: `list` walks only the requested subtree; `write_new` creates with `createDocument` and, if the returned document's display name differs from the requested one, deletes it and throws `AlreadyExists`; `replace` deletes the target, then `renameDocument`; every name component with `/`, `..` or NUL is refused), `TreePicker.kt` (`MethodChannel("lemusync/folders")`: `pickTree(emulator)` launches `ACTION_OPEN_DOCUMENT_TREE`, takes the persistable read+write grant, stores `{emulator → uri}` in `SharedPreferences` (the only copy; Rust never reads it), calls `host_add_tree`, returns `true`/`false`; `hasTree(emulator)`), `MainActivity.kt` (after `Bridge.initTls`: `host_start(filesDir, KeystoreSecrets, trees from SharedPreferences)`; a failure is logged and leaves the app on the connection gate's "not running" state). `AndroidManifest.xml`: no new permissions; `android:allowBackup="false"`. android.md as built.

- [x] **Step 1: failing tests:** JVM unit tests (`app/android/app/src/test`): name-component validation, the secret file name mapping, the stored-URI map round trip. SAF and the Keystore are exercised in Task 15.
- [x] **Step 2–4:** FAIL, implement, `cd app/android && ./gradlew testDebugUnitTest`, `cd app && flutter build apk --debug`, `just check`.
- [x] **Step 5:** docs; tick. **Commit** `feat(android): keystore secrets, SAF folder and the engine host`.

### Task 10: bridge setup calls (3c Task 9)

As [3c Task 9](phase-3c-flows.md#task-9-bridge-setup-calls), including FRB codegen and the committed generated Dart; tick its boxes in 3c too. **Commit** `feat(bridge): add the setup calls`.

- [x] Done as 3c Task 9 (2026-11-29).

### Task 11: folders in Dart: pick and Apply

**Files:** `app/lib/app/folder_picker.dart` (`abstract class FolderPicker { Future<bool> pickEmulatorFolder(String emulator); Future<String?> pickDirectory(); bool get supportsLocalFolder; bool get needsApply; }`; `PlatformFolderPicker`: the `lemusync/folders` channel on Android, `file_selector` + `grant_add` on desktop; `FakeFolderPicker`), `app/lib/app/folders.dart` (controller over `folders_pending`/`folders_apply`, Android only), a Home `LsBanner` "N saves are ready for Dolphin. Close Dolphin, then tap Apply." with Apply → confirmation (Cancel focused) → `folders_apply` → result text (applied, skipped, "kept Dolphin's save" count). Pending is fetched on app start, on resume and when `last_sync_ms` changes (no polling). ARB keys (en + es): `foldersPendingBanner`, `foldersApply`, `foldersApplyConfirmTitle`, `foldersApplyConfirmBody` ("Close Dolphin first…"), `foldersApplied`, `foldersKeptEmulator`, `hostErrorEngineLocked`, `hostErrorBindFailed`, `hostErrorConfig`, `hostErrorSecrets`, `hostErrorTree`, `setupChooseEmulatorFolder`.

- [x] **Step 1: failing tests** (fakes): Android path calls `pickTree` with the emulator id and maps `false` to cancelled; desktop path calls `grant_add` with the chosen directory; `supportsLocalFolder` false and `needsApply` true on Android; banner hidden with 0 pending; Cancel calls nothing; Confirm calls `folders_apply` once. Golden: Home with the banner at 390, light, en and es (2 PNGs), opened and reviewed.
- [x] **Step 2–4:** FAIL, implement, `flutter test`, `cargo xtask i18n-check`, `just check`.
- [x] **Step 5:** docs (app-shell, navigation); tick. **Commit** `feat(app): pick emulator folders and apply saves on Android`.

### Task 12: setup components (3c Task 10)

As [3c Task 10](phase-3c-flows.md#task-10-setup-components); tick 3c too. **Commit** `feat(design): add the wizard step and secret field`.

- [x] **Step 1:** tests, goldens, gallery and design-system §Components; 3c Task 10 ticked in the same commit.

### Task 13: First run (3c Task 11) with the Android deltas

As [3c Task 11](phase-3c-flows.md#task-11-first-run-create), plus: the Storage step lists S3-compatible only when `!supportsLocalFolder`; Find emulators shows, for each profile with no install, "Choose <emulator>'s folder" (`setupChooseEmulatorFolder`) through `FolderPicker` (Android) or "Add a folder" (desktop), then scans again; Home's not-set-up state hides the CLI lines on Android (D64); host error codes show their strings. Tick 3c too. **Commit** `feat(app): set up LemuSync from the app`.

- [x] Done as 3c Task 11 (2026-11-30).

### Task 14: Join (3c Task 12) with the Android deltas

As [3c Task 12](phase-3c-flows.md#task-12-join-existing) in D65's order (Find emulators before Map accounts), plus the Storage and Find emulators deltas from Task 13; Map accounts proposes Dolphin's implicit account for the player with the same name or the only player. On Android the Initial sync ends with the Apply step (same confirmation as Task 11) so the pulled saves reach Dolphin's folder. Tick 3c too. **Commit** `feat(app): join an existing repo from the app`.

- [x] Join and account mapping implemented as 3c Task 12 (2026-11-30). Both setup flows request the first sync after confirmation.

### Task 15: Android build, emulator smoke and the maintainer's phone (gate)

- [x] **Step 1:** `cd app && flutter build apk --release --split-per-abi`; install the x86_64 APK on the `Pixel_8` AVD; the app starts, `adb logcat` shows the host started and the socket bound (V-AND-6), Home shows the not-set-up state with Set up. Record the results in android.md (W3).
- [ ] **Step 2 (pending, maintainer):** if a Dolphin for Android APK from the official site (dolphin-emu.org, checksum checked) can be installed on the AVD: start it once, then in LemuSync choose Dolphin's folder and record V-AND-7, V-AND-8 and V-AND-10. Else record "pending, maintainer". Storage probes only against a throwaway test bucket, never the maintainer's.
- [ ] **Step 3: maintainer (stop here).** On the phone: install the arm64 APK, Join with the R2 storage and the passphrase, choose Dolphin's folder, map Dolphin's account to Daniel, initial sync, close Dolphin, Apply, open Dolphin: Twilight Princess's save is in the memory card. Save in game on the phone, open LemuSync, Sync now; on the PC `lemusync history` shows the phone's version. Tick when approved.

**Smoke result (2026-11-30).** Release APKs built for all three ABIs. The Android 14 Pixel 8 AVD booted using host graphics with snapshots disabled. The x86_64 APK installed and launched. Home offered Set up, Join opened the storage step, and the application socket listened with SELinux enforcing. Startup originally treated an empty device as a repo with no players. The engine service now reports `NotSetUp` before any sync and clears it once status confirms a repo. The rebuilt APK passed the same smoke test. The official Dolphin download and release pages did not provide an Android APK checksum, so the Dolphin provider checks remain on the maintainer's phone.

## Verify

V-AND-6 to V-AND-11 (android.md), each with the task that settles it.

## Self-review

- **Goal coverage:** join from the app (14), Dolphin folder (3, 9, 11, 13), pull and apply (5, 6, 8, 11), engine host (2, 4, 7, 8), desktop setup flows (10–14), acceptance on the phone (15).
- **Rules:** B1 (new crate with one job, layers checked); B2 (private socket, Keystore secrets, writes only into the user-picked folder, untrusted names refused, caps); B3 (the folder is written only after the user closes Dolphin and only over unchanged files, journaled replace with recovery, no deletes, both sides backed up when they differ, no background syncs that skip the hooks); F1/F3 (same screens and steps, one Storage option fewer on Android: D64; Join order the same everywhere: D65); P1 (no `SaveFs` rewrite, no new packages); P5 (each desktop setup step has its CLI command); P6; W3 (V-AND-6–11).
- **Not in this plan (Phase 4b):** foreground service and WorkManager, launching from the app, Live Updates, more emulators, local folder and Google Drive on Android, a real conflict for `kept_emulator`.
