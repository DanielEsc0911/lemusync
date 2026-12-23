//! The tray's "Open library": find the desktop app and start it on its Games destination.
//! Spec: docs/specs/ui/status-and-notifications.md §Desktop tray and menu bar, decision D53.
//!
//! The lookup is pure over (the daemon's own folder, `PATH`, an exists check) so it is
//! tested without touching the file system. The spawn is argv only, never a shell (B2).
//! Under systemd the GUI gets its own transient scope (`systemd-run --user --scope`).

use std::cell::Cell;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The Linux GUI executable's name (release §Install layout).
pub const GUI_NAME: &str = "lemusync-gui";

/// The link the app opens on: the Games destination (navigation §Deep links).
pub const LIBRARY_LINK: &str = "lemusync://games";

/// Where the GUI is: next to the daemon's executable first (`~/.cargo/bin`, deb/rpm
/// `/usr/bin`), then one up when that folder is `bin` (the `.tar.gz` puts the daemon in
/// `lemusync/bin/` and the GUI in `lemusync/`), then in `PATH` (minimal under systemd, so only a
/// fallback). Relative `PATH` entries are skipped: they would resolve against the daemon's
/// working directory.
#[must_use]
pub fn find_gui(
    exe_dir: Option<&Path>,
    path_var: Option<&OsStr>,
    exists: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    let beside = exe_dir.map(|d| d.join(GUI_NAME));
    let above_bin = exe_dir
        .filter(|d| d.file_name() == Some(OsStr::new("bin")))
        .and_then(Path::parent)
        .map(|d| d.join(GUI_NAME));
    let in_path = path_var
        .map(|p| std::env::split_paths(p).collect::<Vec<_>>())
        .unwrap_or_default()
        .into_iter()
        .filter(|d| d.is_absolute())
        .map(|d| d.join(GUI_NAME));
    beside
        .into_iter()
        .chain(above_bin)
        .chain(in_path)
        .find(|p| exists(p))
}

/// True when the daemon can show a window: its environment names a Wayland or X11 display.
#[must_use]
pub fn has_display(var: impl Fn(&str) -> Option<String>) -> bool {
    ["WAYLAND_DISPLAY", "DISPLAY"]
        .iter()
        .any(|k| var(k).is_some_and(|v| !v.is_empty()))
}

/// The argv a click runs: the GUI and the library link, nothing else.
#[must_use]
pub fn library_argv(gui: &Path) -> [&OsStr; 2] {
    [gui.as_os_str(), OsStr::new(LIBRARY_LINK)]
}

/// Where `systemd-run` may be, in order. Absolute paths only, never `PATH` (B2).
pub const SYSTEMD_RUN: [&str; 2] = ["/usr/bin/systemd-run", "/bin/systemd-run"];

/// True when the daemon runs as a systemd unit: systemd sets `INVOCATION_ID` for every unit.
#[must_use]
pub fn under_systemd(var: impl Fn(&str) -> Option<String>) -> bool {
    var("INVOCATION_ID").is_some_and(|v| !v.is_empty())
}

/// The first `systemd-run` of [`SYSTEMD_RUN`] that exists.
#[must_use]
pub fn find_systemd_run(exists: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    SYSTEMD_RUN.iter().map(PathBuf::from).find(|p| exists(p))
}

/// What every scoped launch passes to `systemd-run`: a transient scope of the user manager.
pub const SCOPE_ARGS: [&str; 4] = ["--user", "--scope", "--collect", "--quiet"];

/// `<systemd_run> <SCOPE_ARGS> <options> -- <command>`: `command` in its own transient scope,
/// out of the daemon's cgroup. Shared by the GUI launch and the emulator launch.
#[must_use]
pub fn scope_argv<'a>(
    systemd_run: &'a Path,
    options: &[&'a OsStr],
    command: &[&'a OsStr],
) -> Vec<&'a OsStr> {
    [systemd_run.as_os_str()]
        .into_iter()
        .chain(SCOPE_ARGS.iter().map(OsStr::new))
        .chain(options.iter().copied())
        .chain([OsStr::new("--")])
        .chain(command.iter().copied())
        .collect()
}

/// The argv that starts the GUI in its own transient scope, so
/// `systemctl --user stop/restart lemusyncd` doesn't kill the window.
#[must_use]
pub fn scoped_argv<'a>(systemd_run: &'a Path, gui: &'a Path) -> Vec<&'a OsStr> {
    scope_argv(systemd_run, &[], &library_argv(gui))
}

/// The GUI this daemon would start, if it can show one now. Linux only: the other desktops
/// have no tray yet (Phase 2 Task 11), so there is nothing to click.
#[must_use]
pub fn locate() -> Option<PathBuf> {
    if !cfg!(target_os = "linux") || !has_display(|k| std::env::var(k).ok()) {
        return None;
    }
    let exe = std::env::current_exe().ok();
    let path = std::env::var_os("PATH");
    find_gui(
        exe.as_deref().and_then(Path::parent),
        path.as_deref(),
        Path::is_file,
    )
}

/// How long the tray trusts the last [`locate`] when it rebuilds the menu.
pub const PRESENCE_TTL: Duration = Duration::from_secs(30);

/// The last "is the GUI there" answer and when it was found, so a status rebuild doesn't
/// walk the file system each time. A click re-checks for real ([`PresenceCache::set`]).
#[derive(Debug, Default)]
pub struct PresenceCache(Cell<Option<(Instant, bool)>>);

impl PresenceCache {
    /// The cached answer while it is younger than [`PRESENCE_TTL`], else `check()`'s.
    pub fn get(&self, now: Instant, check: impl FnOnce() -> bool) -> bool {
        match self.0.get() {
            Some((at, found)) if now.saturating_duration_since(at) < PRESENCE_TTL => found,
            _ => {
                let found = check();
                self.set(now, found);
                found
            }
        }
    }

    /// Records a fresh answer (the click path's own lookup).
    pub fn set(&self, now: Instant, found: bool) {
        self.0.set(Some((now, found)));
    }
}

/// Starts the GUI on the library: no shell, null stdio, its own process group. Under systemd
/// it runs through `systemd-run --user --scope` so it leaves the daemon's cgroup (a stop or
/// restart of the unit would kill it otherwise); if `systemd-run` is missing, can't be
/// spawned or exits with a failure within [`SCOPE_GRACE`], the GUI is started directly. A
/// detached thread reaps the child, so no zombie stays.
///
/// # Errors
/// The GUI isn't an executable file, or the direct spawn's error.
pub fn open_library(gui: &Path) -> std::io::Result<()> {
    // Checked up front: a scoped launch would only report it from inside `systemd-run`.
    runnable(gui)?;
    let scoped = under_systemd(|k| std::env::var(k).ok())
        .then(|| find_systemd_run(Path::is_file))
        .flatten();
    if let Some(sr) = scoped {
        match spawn(&scoped_argv(&sr, gui)) {
            Ok(child) => {
                let gui = gui.to_owned();
                return reap(child, move |failed_fast| {
                    if failed_fast {
                        tracing::warn!("systemd-run failed; starting the app directly");
                        if let Ok(c) = spawn(&library_argv(&gui)) {
                            let _ = reap(c, |_| {});
                        }
                    }
                });
            }
            Err(e) => tracing::warn!("systemd-run did not start ({e}); starting the app directly"),
        }
    }
    let child = spawn(&library_argv(gui))?;
    reap(child, |_| {})
}

/// A scoped launch that exits with a failure this soon is taken as `systemd-run` failing
/// (no user bus, no manager) and the GUI is started directly.
pub const SCOPE_GRACE: Duration = Duration::from_secs(2);

pub(crate) fn runnable(gui: &Path) -> std::io::Result<()> {
    let meta = std::fs::metadata(gui)?;
    if !meta.is_file() {
        return Err(std::io::ErrorKind::NotFound.into());
    }
    #[cfg(unix)]
    if std::os::unix::fs::PermissionsExt::mode(&meta.permissions()) & 0o111 == 0 {
        return Err(std::io::ErrorKind::PermissionDenied.into());
    }
    Ok(())
}

fn spawn(argv: &[&OsStr]) -> std::io::Result<std::process::Child> {
    use std::process::{Command, Stdio};
    let (program, rest) = argv.split_first().ok_or(std::io::ErrorKind::InvalidInput)?;
    let mut cmd = Command::new(program);
    cmd.args(rest)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    cmd.spawn()
}

/// Waits on `child` in a detached thread; `then(failed_fast)` runs after it exits.
fn reap(
    mut child: std::process::Child,
    then: impl FnOnce(bool) + Send + 'static,
) -> std::io::Result<()> {
    let started = Instant::now();
    std::thread::Builder::new()
        .name("gui-reaper".into())
        .spawn(move || {
            let failed = child.wait().map_or(true, |s| !s.success());
            then(failed && started.elapsed() < SCOPE_GRACE);
        })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;

    fn path_of(dirs: &[&str]) -> OsString {
        std::env::join_paths(dirs).unwrap()
    }

    #[test]
    fn the_daemons_own_folder_wins_over_path() {
        let path = path_of(&["/usr/bin"]);
        let found = find_gui(Some(Path::new("/home/u/.cargo/bin")), Some(&path), |_| true);
        assert_eq!(
            found,
            Some(PathBuf::from("/home/u/.cargo/bin/lemusync-gui"))
        );
    }

    #[test]
    fn the_tar_layout_finds_the_gui_above_bin() {
        let exists = |p: &Path| p == Path::new("/opt/lemusync/lemusync-gui");
        let found = find_gui(Some(Path::new("/opt/lemusync/bin")), None, exists);
        assert_eq!(found, Some(PathBuf::from("/opt/lemusync/lemusync-gui")));
        // Only a folder named `bin` looks one up.
        assert_eq!(
            find_gui(Some(Path::new("/opt/lemusync/x")), None, exists),
            None
        );
    }

    // Unix paths: `/usr/bin` isn't absolute on Windows, and the tray launch is Linux only.
    #[cfg(unix)]
    #[test]
    fn path_is_the_fallback_and_relative_entries_are_skipped() {
        let path = path_of(&["bin", "/opt/x", "/usr/bin"]);
        let exists = |p: &Path| p == Path::new("/usr/bin/lemusync-gui") || p.is_relative();
        let found = find_gui(Some(Path::new("/home/u/.cargo/bin")), Some(&path), exists);
        assert_eq!(found, Some(PathBuf::from("/usr/bin/lemusync-gui")));
    }

    #[test]
    fn nothing_found_is_none() {
        let path = path_of(&["/usr/bin"]);
        assert_eq!(
            find_gui(Some(Path::new("/a")), Some(&path), |_| false),
            None
        );
        assert_eq!(find_gui(None, None, |_| true), None);
    }

    #[test]
    fn a_display_needs_wayland_or_x11() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |k: &str| {
                pairs
                    .iter()
                    .find(|(n, _)| *n == k)
                    .map(|(_, v)| (*v).to_owned())
            }
        };
        assert!(has_display(env(&[("WAYLAND_DISPLAY", "wayland-0")])));
        assert!(has_display(env(&[("DISPLAY", ":0")])));
        assert!(!has_display(env(&[("DISPLAY", "")])));
        assert!(!has_display(env(&[])));
    }

    #[test]
    fn the_argv_is_the_gui_and_the_games_link() {
        let gui = Path::new("/usr/bin/lemusync-gui");
        assert_eq!(
            library_argv(gui),
            [
                OsStr::new("/usr/bin/lemusync-gui"),
                OsStr::new("lemusync://games")
            ]
        );
    }

    #[cfg(unix)]
    #[test]
    fn open_library_runs_the_program_with_the_link() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("argv");
        let gui = dir.path().join(GUI_NAME);
        std::fs::write(
            &gui,
            format!(
                "#!/bin/sh\nprintf '%s' \"$1\" > '{}.tmp' && mv '{0}.tmp' '{0}'\n",
                out.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&gui, std::fs::Permissions::from_mode(0o755)).unwrap();
        open_library(&gui).unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !out.exists() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(std::fs::read_to_string(&out).unwrap(), LIBRARY_LINK);
    }

    #[test]
    fn under_systemd_the_gui_gets_its_own_scope() {
        let sr = Path::new("/usr/bin/systemd-run");
        let gui = Path::new("/home/u/.cargo/bin/lemusync-gui");
        assert_eq!(
            scoped_argv(sr, gui),
            [
                "/usr/bin/systemd-run",
                "--user",
                "--scope",
                "--collect",
                "--quiet",
                "--",
                "/home/u/.cargo/bin/lemusync-gui",
                "lemusync://games",
            ]
            .map(OsStr::new)
        );
    }

    // Unix paths: `/usr/bin` isn't absolute on Windows, and the tray launch is Linux only.
    #[cfg(unix)]
    #[test]
    fn systemd_run_is_found_only_at_absolute_paths() {
        assert_eq!(
            find_systemd_run(|p| p == Path::new("/bin/systemd-run")),
            Some(PathBuf::from("/bin/systemd-run"))
        );
        assert_eq!(
            find_systemd_run(|_| true),
            Some(PathBuf::from("/usr/bin/systemd-run"))
        );
        assert_eq!(find_systemd_run(|_| false), None);
        assert!(SYSTEMD_RUN.iter().all(|p| Path::new(p).is_absolute()));
    }

    #[test]
    fn invocation_id_means_systemd() {
        assert!(under_systemd(|_| Some("abc".into())));
        assert!(!under_systemd(|_| Some(String::new())));
        assert!(!under_systemd(|_| None));
    }

    #[test]
    fn presence_is_cached_for_the_ttl() {
        let cache = PresenceCache::default();
        let t0 = Instant::now();
        assert!(cache.get(t0, || true));
        // Within the TTL the old answer stands without a lookup.
        assert!(cache.get(t0 + Duration::from_secs(29), || panic!("looked up")));
        // After it, a fresh lookup.
        assert!(!cache.get(t0 + PRESENCE_TTL, || false));
        // A click's own lookup replaces the answer at once.
        cache.set(t0 + PRESENCE_TTL, true);
        assert!(cache.get(t0 + PRESENCE_TTL, || panic!("looked up")));
    }

    #[test]
    fn a_missing_gui_is_an_error() {
        assert!(open_library(Path::new("/nonexistent/lemusync-gui")).is_err());
    }
}
