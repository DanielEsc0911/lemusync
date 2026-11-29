//! The tray's "Open library": find the desktop app and start it on its Games destination.
//! Spec: docs/specs/ui/status-and-notifications.md §Desktop tray and menu bar, decision D53.
//!
//! The lookup is pure over (the daemon's own folder, `PATH`, an exists check) so it is
//! tested without touching the file system. The spawn is argv only, never a shell (B2).

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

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

/// Starts the GUI on the library: no shell, null stdio, its own process group (so a signal
/// to the daemon's group doesn't reach it). A detached thread reaps it, so no zombie stays.
///
/// # Errors
/// The spawn's error (missing file, no permission).
pub fn open_library(gui: &Path) -> std::io::Result<()> {
    use std::process::{Command, Stdio};
    let [program, link] = library_argv(gui);
    let mut cmd = Command::new(program);
    cmd.arg(link)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    let mut child = cmd.spawn()?;
    std::thread::Builder::new()
        .name("gui-reaper".into())
        .spawn(move || {
            let _ = child.wait();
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
    fn a_missing_gui_is_an_error() {
        assert!(open_library(Path::new("/nonexistent/lemusync-gui")).is_err());
    }
}
