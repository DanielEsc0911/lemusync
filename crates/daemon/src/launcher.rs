//! Starting an emulator from the daemon. Under systemd it goes in its own transient scope, so
//! `systemctl --user stop/restart lemusyncd` doesn't kill a running game and its memory isn't
//! counted as the daemon's. Argv only, never a shell (B2).
//! Spec: docs/specs/reliability.md §Always on.
//!
//! `systemd-run --scope` execs the program in place, so the pid, process group, wait and exit
//! code stay the emulator's. Whether it works is probed first with `true`: a game is started
//! exactly once, never retried.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use lemusync_engine::{Child, Launcher, OsLauncher};

use crate::gui;

/// How long a probe may take before it is killed and the emulator starts directly.
pub const PROBE_TIMEOUT: Duration = Duration::from_secs(2);

/// The probe's program, the first that exists. Absolute paths only (B2).
pub const TRUE: [&str; 2] = ["/bin/true", "/usr/bin/true"];

/// systemd ≥ 254 expands `${VAR}` and `$$` in a scope's command unless told not to, which
/// would change a game path holding a `$`. Older versions don't know the option.
pub const NO_EXPAND: &str = "--expand-environment=no";

/// [`OsLauncher`], through `systemd-run --user --scope` when there is one to use.
pub struct ScopedLauncher {
    systemd_run: Option<PathBuf>,
    timeout: Duration,
}

impl ScopedLauncher {
    /// Scoped when this is Linux, the daemon is a systemd unit and `systemd-run` exists.
    #[must_use]
    pub fn detect() -> Self {
        let scoped = cfg!(target_os = "linux") && gui::under_systemd(|k| std::env::var(k).ok());
        Self::new(
            scoped
                .then(|| gui::find_systemd_run(Path::is_file))
                .flatten(),
            PROBE_TIMEOUT,
        )
    }

    /// With the `systemd-run` to use (`None`: always start directly).
    #[must_use]
    pub fn new(systemd_run: Option<PathBuf>, timeout: Duration) -> Self {
        Self {
            systemd_run,
            timeout,
        }
    }

    /// The scoped argv for `argv`, or `None` to start it directly. Only an absolute, runnable
    /// program is scoped: anything else goes to [`OsLauncher`] as is, so it fails (or is
    /// looked up) exactly as without systemd, not as an exit code of `systemd-run`.
    fn scoped(&self, argv: &[OsString]) -> Option<Vec<OsString>> {
        let systemd_run = self.systemd_run.as_deref()?;
        let program = Path::new(argv.first()?);
        if !program.is_absolute() || gui::runnable(program).is_err() {
            return None;
        }
        let command: Vec<&OsStr> = argv.iter().map(OsString::as_os_str).collect();
        let options = self.probe(systemd_run, &command)?;
        Some(
            gui::scope_argv(systemd_run, options, &command)
                .into_iter()
                .map(OsStr::to_owned)
                .collect(),
        )
    }

    /// The extra options a scope of `command` needs, or `None` when no scope can be made.
    fn probe(&self, systemd_run: &Path, command: &[&OsStr]) -> Option<&'static [&'static OsStr]> {
        static NO_EXPANSION: std::sync::LazyLock<[&OsStr; 1]> =
            std::sync::LazyLock::new(|| [OsStr::new(NO_EXPAND)]);
        let ok = TRUE.iter().map(Path::new).find(|p| p.is_file())?;
        let run = |options: &[&OsStr]| {
            let argv = gui::scope_argv(systemd_run, options, &[ok.as_os_str()]);
            succeeds(&argv, self.timeout)
        };
        match run(&*NO_EXPANSION) {
            Ok(true) => return Some(&*NO_EXPANSION),
            // systemd < 254 rejects the option and never expands. Without it only a command
            // with no `$` is safe to scope, in case the failure was something else.
            Ok(false) => {
                let dollar = command.iter().any(|a| a.as_encoded_bytes().contains(&b'$'));
                if !dollar && matches!(run(&[]), Ok(true)) {
                    return Some(&[]);
                }
            }
            Err(e) => tracing::warn!("systemd-run probe: {e}"),
        }
        tracing::warn!("no systemd scope; starting the emulator in the daemon's own cgroup");
        None
    }
}

impl Launcher for ScopedLauncher {
    fn spawn(&self, argv: &[OsString]) -> std::io::Result<Box<dyn Child>> {
        match self.scoped(argv) {
            Some(scoped) => OsLauncher.spawn(&scoped),
            None => OsLauncher.spawn(argv),
        }
    }
}

/// Runs `argv` with null stdio and says whether it exited 0. Past `timeout` it is killed and
/// reaped, and that is an error.
fn succeeds(argv: &[&OsStr], timeout: Duration) -> std::io::Result<bool> {
    let (program, rest) = argv.split_first().ok_or(std::io::ErrorKind::InvalidInput)?;
    let mut child = Command::new(program)
        .args(rest)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let started = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status.success());
        }
        if started.elapsed() >= timeout {
            // It may have exited meanwhile; the wait reaps it either way.
            let _ = child.kill();
            child.wait()?;
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}
