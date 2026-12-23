//! `ScopedLauncher` with a fake `systemd-run`. Its own test binary: real processes are
//! spawned here (crates/engine/tests/launcher.rs).
#![cfg(unix)]
#![allow(clippy::unwrap_used)] // tests: a failure here is a failed test

use std::ffi::OsString;
use std::io::ErrorKind;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use lemusync_daemon::launcher::{NO_EXPAND, ScopedLauncher, TRUE};
use lemusync_engine::Launcher;

/// One test at a time: a fork while another test still writes a script gives `ETXTBSY`.
fn alone() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(PoisonError::into_inner)
}

fn script(path: &Path, body: &str) {
    std::fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// A fake `systemd-run`: logs its argv (one line each, `end` after), runs `before`, then
/// execs what follows `--`, as `--scope` does.
fn fake(dir: &Path, before: &str) -> (ScopedLauncher, PathBuf) {
    let (sr, log) = (dir.join("systemd-run"), dir.join("calls"));
    let log_path = log.display();
    script(
        &sr,
        &format!(
            "{{ printf '%s\\n' \"$@\"; echo end; }} >> '{log_path}'\n{before}\n\
             while [ \"$1\" != -- ]; do shift; done; shift; exec \"$@\""
        ),
    );
    (ScopedLauncher::new(Some(sr), Duration::from_secs(30)), log)
}

/// A fake emulator that logs one line per run with its arguments and exits `code`.
fn emulator(dir: &Path, code: i32) -> (OsString, PathBuf) {
    let (exe, ran) = (dir.join("emu lator"), dir.join("ran"));
    let ran_path = ran.display();
    script(
        &exe,
        &format!("printf '<%s>' \"$@\" >> '{ran_path}'; echo >> '{ran_path}'; exit {code}"),
    );
    (exe.into_os_string(), ran)
}

fn run(launcher: &ScopedLauncher, argv: &[OsString]) -> i32 {
    launcher.spawn(argv).unwrap().wait().unwrap()
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

fn probe_line() -> &'static str {
    TRUE.iter().find(|p| Path::new(p).is_file()).unwrap()
}

const ARGS: [&str; 3] = ["Zelda \"TP\"; $(x).iso", "${HOME} $$ %h", "-b"];
const LOGGED: &str = "<Zelda \"TP\"; $(x).iso><${HOME} $$ %h><-b>\n";
const PREFIX: &str = "--user\n--scope\n--collect\n--quiet\n";

#[test]
fn the_emulator_starts_in_a_scope_with_its_argv_and_exit_code() {
    let _alone = alone();
    let dir = tempfile::tempdir().unwrap();
    let (launcher, log) = fake(dir.path(), "");
    let (exe, ran) = emulator(dir.path(), 4);
    let mut argv = vec![exe.clone()];
    argv.extend(ARGS.map(OsString::from));
    assert_eq!(run(&launcher, &argv), 4);
    let probe = format!("{PREFIX}{NO_EXPAND}\n--\n{}\nend\n", probe_line());
    let launch = format!(
        "{PREFIX}{NO_EXPAND}\n--\n{}\n{}\nend\n",
        exe.to_str().unwrap(),
        ARGS.join("\n")
    );
    assert_eq!(read(&log), probe + &launch);
    // Non-zero at once, still exactly one run.
    assert_eq!(read(&ran), LOGGED);
}

#[test]
fn a_failed_probe_starts_the_emulator_directly_once() {
    let _alone = alone();
    let dir = tempfile::tempdir().unwrap();
    let (launcher, log) = fake(dir.path(), "exit 1");
    let (exe, ran) = emulator(dir.path(), 3);
    let mut argv = vec![exe];
    argv.extend(ARGS.map(OsString::from));
    assert_eq!(run(&launcher, &argv), 3);
    assert_eq!(read(&ran), LOGGED);
    // With a `$` in the command there is no second probe without the option.
    assert_eq!(read(&log).matches("end\n").count(), 1);
}

#[test]
fn an_older_systemd_run_gets_no_expansion_option() {
    let _alone = alone();
    let dir = tempfile::tempdir().unwrap();
    let before = format!("case \" $* \" in *' {NO_EXPAND} '*) exit 1;; esac");
    let (launcher, log) = fake(dir.path(), &before);
    let (exe, ran) = emulator(dir.path(), 0);
    assert_eq!(run(&launcher, &[exe.clone(), "a b".into()]), 0);
    assert_eq!(read(&ran), "<a b>\n");
    let launch = format!("{PREFIX}--\n{}\na b\nend\n", exe.to_str().unwrap());
    assert!(read(&log).ends_with(&launch));
}

#[test]
fn a_hung_probe_is_bounded() {
    let _alone = alone();
    let dir = tempfile::tempdir().unwrap();
    let sr = dir.path().join("systemd-run");
    script(&sr, "exec sleep 30");
    let launcher = ScopedLauncher::new(Some(sr), Duration::from_millis(200));
    let (exe, ran) = emulator(dir.path(), 5);
    let started = Instant::now();
    assert_eq!(run(&launcher, &[exe, "x".into()]), 5);
    assert!(started.elapsed() < Duration::from_secs(10));
    assert_eq!(read(&ran), "<x>\n");
}

#[test]
fn a_program_that_cant_start_is_the_same_error_as_without_a_scope() {
    let _alone = alone();
    let dir = tempfile::tempdir().unwrap();
    let (launcher, log) = fake(dir.path(), "");
    let plain = dir.path().join("plain");
    std::fs::write(&plain, "x").unwrap();
    let cases = [
        (dir.path().join("missing"), ErrorKind::NotFound),
        (plain, ErrorKind::PermissionDenied),
    ];
    for (program, kind) in cases {
        let err = launcher.spawn(&[program.into()]).err().unwrap();
        assert_eq!(err.kind(), kind);
    }
    let err = launcher.spawn(&[]).err().unwrap();
    assert_eq!(err.kind(), ErrorKind::InvalidInput);
    // A bare name is looked up as before, never scoped.
    assert_eq!(run(&launcher, &["true".into()]), 0);
    assert_eq!(read(&log), "");
}

/// By hand, with the real `systemd-run` and only `sh`:
/// `systemd-run --user --wait --collect --pipe <this test binary> --ignored --nocapture`
#[test]
#[ignore = "needs a real systemd user manager"]
fn real_scope() {
    let _alone = alone();
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("cgroup");
    let argv = [
        "/bin/sh",
        "-c",
        "{ cat /proc/self/cgroup; printf '%s\\n' \"$1\"; } > \"$0\"; exit 6",
    ];
    let mut argv: Vec<OsString> = argv.map(OsString::from).into();
    argv.push(out.clone().into());
    argv.push("${HOME} $$".into());
    assert_eq!(run(&ScopedLauncher::detect(), &argv), 6);
    let got = read(&out);
    println!("own: {}child: {got}", read(Path::new("/proc/self/cgroup")));
    assert!(got.contains("/run-") && got.contains(".scope"));
    assert!(got.ends_with("${HOME} $$\n"));
}
