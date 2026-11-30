//! Calls for first run and Join (3c): create or unlock the repo, add the storage, grant
//! folders, scan, add a player, map accounts and confirm the first sync. One short
//! connection each, with a timeout, like `flows`. Secrets arrive as [`Secret`]; an error
//! message that echoes one is redacted before it leaves (B2).
//! Spec: docs/specs/security.md (Local IPC), docs/specs/ui/app-shell.md (Data flow).

use std::time::Duration;

use lemusync_api::{JoinWire, MapChoiceWire, Request, Response, Secret};
use lemusync_ipc::IpcError;
use zeroize::Zeroizing;

use super::Link;
use super::calls::{CallError, connect, connection_from, exchange};
use super::model::ConnectionState;
use super::setup_model::{InitDto, MapChoiceDto, MapOutcomeDto, ScanDto};

/// Calls that probe the storage or write a repo (`init`, `join`, `backend add s3`).
pub(crate) const PROBE_TIMEOUT: Duration = Duration::from_secs(120);
/// Small local reads and writes in the daemon.
pub(crate) const QUICK_TIMEOUT: Duration = Duration::from_secs(30);

const REDACTED: &str = "[redacted]";

fn redact(text: &mut String, secrets: &[&str]) {
    for s in secrets.iter().filter(|s| !s.is_empty()) {
        if text.contains(s) {
            *text = text.replace(s, REDACTED);
        }
    }
}

/// Removes every secret from the text of a failure.
fn scrub(state: ConnectionState, secrets: &[&str]) -> ConnectionState {
    match state {
        ConnectionState::Failed { code, mut message } => {
            redact(&mut message, secrets);
            ConnectionState::Failed { code, message }
        }
        ConnectionState::Refused { mut message } => {
            redact(&mut message, secrets);
            ConnectionState::Refused { message }
        }
        other => other,
    }
}

async fn one<T>(
    link: &Link,
    request: Request,
    limit: Duration,
    secrets: &[&str],
    pick: impl FnOnce(Response) -> Option<T>,
) -> Result<T, ConnectionState> {
    let run = async {
        let mut client = connect(link).await?;
        let response = exchange(&mut client, request, limit)
            .await
            .map_err(CallError::into_state)?;
        pick(response).ok_or_else(|| connection_from(IpcError::Protocol))
    };
    run.await.map_err(|e| scrub(e, secrets))
}

fn done(r: &Response) -> Option<()> {
    matches!(r, Response::Done).then_some(())
}

fn copy(s: &Secret) -> Zeroizing<String> {
    Zeroizing::new(s.expose().to_owned())
}

/// Creates the repo with a new passphrase; returns the device and the recovery key.
pub(crate) async fn init(link: &Link, passphrase: Secret) -> Result<InitDto, ConnectionState> {
    let text = copy(&passphrase);
    let request = Request::Init { passphrase };
    one(
        link,
        request,
        PROBE_TIMEOUT,
        &[text.as_str()],
        |r| match r {
            Response::Init { report, recovery } => {
                Some(InitDto::new(&report, recovery.expose().to_owned()))
            }
            _ => None,
        },
    )
    .await
}

async fn join(link: &Link, secret: JoinWire, text: &str) -> Result<String, ConnectionState> {
    let request = Request::Join { secret };
    one(link, request, PROBE_TIMEOUT, &[text], |r| match r {
        Response::Join(report) => Some(report.device),
        _ => None,
    })
    .await
}

/// Unlocks an existing repo with its passphrase; returns this device's name.
pub(crate) async fn join_passphrase(
    link: &Link,
    passphrase: Secret,
) -> Result<String, ConnectionState> {
    let text = copy(&passphrase);
    join(link, JoinWire::Passphrase(passphrase), &text).await
}

/// Unlocks an existing repo with its recovery key; returns this device's name.
pub(crate) async fn join_recovery(link: &Link, key: Secret) -> Result<String, ConnectionState> {
    let text = copy(&key);
    join(link, JoinWire::Recovery(key), &text).await
}

/// Uses a local folder as the storage.
pub(crate) async fn backend_add_fs(link: &Link, path: &str) -> Result<(), ConnectionState> {
    let request = Request::BackendAddFs { path: path.into() };
    one(link, request, QUICK_TIMEOUT, &[], |r| done(&r)).await
}

/// Uses an S3-compatible bucket as the storage; the daemon probes it.
pub(crate) async fn backend_add_s3(
    link: &Link,
    endpoint: &str,
    bucket: &str,
    region: &str,
    access_key_id: &str,
    secret: Secret,
) -> Result<(), ConnectionState> {
    let text = copy(&secret);
    let request = Request::BackendAddS3 {
        endpoint: endpoint.into(),
        bucket: bucket.into(),
        region: region.into(),
        access_key_id: access_key_id.into(),
        secret,
    };
    one(link, request, PROBE_TIMEOUT, &[text.as_str()], |r| done(&r)).await
}

/// Grants a folder; returns the path the daemon stored.
pub(crate) async fn grant_add(link: &Link, path: &str) -> Result<String, ConnectionState> {
    let request = Request::GrantAdd { path: path.into() };
    one(link, request, QUICK_TIMEOUT, &[], |r| match r {
        Response::Path(p) => Some(p),
        _ => None,
    })
    .await
}

/// Looks for emulator installs, accounts and saves.
pub(crate) async fn scan(link: &Link) -> Result<ScanDto, ConnectionState> {
    one(link, Request::Scan, PROBE_TIMEOUT, &[], |r| match r {
        Response::Scan(s) => Some(ScanDto::from(&s)),
        _ => None,
    })
    .await
}

/// Adds a player.
pub(crate) async fn players_add(link: &Link, name: &str) -> Result<(), ConnectionState> {
    let request = Request::PlayersAdd { name: name.into() };
    one(link, request, QUICK_TIMEOUT, &[], |r| {
        matches!(r, Response::Warnings(_)).then_some(())
    })
    .await
}

/// Maps an emulator account to a player.
pub(crate) async fn accounts_map(
    link: &Link,
    player: &str,
    emulator: &str,
    account: &str,
    choice: MapChoiceDto,
) -> Result<MapOutcomeDto, ConnectionState> {
    let choice = match choice {
        MapChoiceDto::Ask => MapChoiceWire::Ask,
        MapChoiceDto::Keep => MapChoiceWire::Keep,
        MapChoiceDto::Replace => MapChoiceWire::Replace,
    };
    let request = Request::AccountsMap {
        player: player.into(),
        emulator: emulator.into(),
        account: account.into(),
        choice,
    };
    one(link, request, PROBE_TIMEOUT, &[], |r| match r {
        Response::Map(m) => Some(MapOutcomeDto::from(&m)),
        _ => None,
    })
    .await
}

/// Tells the daemon the user confirmed the first sync on this device.
pub(crate) async fn confirm_first_sync(link: &Link) -> Result<(), ConnectionState> {
    one(link, Request::ConfirmFirstSync, PROBE_TIMEOUT, &[], |r| {
        done(&r)
    })
    .await
}

// The link tests drive a fake daemon over a Unix socket; Windows IPC is Phase 2 Task 11.
#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::link::fake::{Answer, Fake, Script, error_body};
    use lemusync_api::{ErrorBody, InitReport, ScanReport};

    fn secret(s: &str) -> Secret {
        Secret::new(Zeroizing::new(s.into()))
    }

    fn with(name: &'static str, answer: Answer<Response>) -> Fake {
        Fake::start(Script {
            replies: vec![(name, answer)],
            ..Script::default()
        })
    }

    fn report() -> InitReport {
        InitReport {
            api_version: lemusync_api::API_VERSION,
            repo: "r".into(),
            device: "deck".into(),
            warnings: vec![],
        }
    }

    #[tokio::test]
    async fn init_sends_the_passphrase_and_returns_the_key_and_device() {
        let fake = with(
            "init",
            Answer::Ok(Response::Init {
                report: report(),
                recovery: secret("RK-1234"),
            }),
        );
        let got = init(&fake.link, secret("pw one")).await.expect("init");
        assert_eq!(got.device, "deck");
        assert_eq!(got.recovery_key, "RK-1234");
        assert_eq!(
            fake.requests(),
            [Request::Init {
                passphrase: secret("pw one")
            }]
        );
        assert!(!format!("{got:?}").contains("RK-1234"));
    }

    #[tokio::test]
    async fn join_sends_the_kind_of_secret_it_was_given() {
        let fake = with("join", Answer::Ok(Response::Join(report())));
        assert_eq!(
            join_passphrase(&fake.link, secret("p")).await.expect("p"),
            "deck"
        );
        assert_eq!(
            join_recovery(&fake.link, secret("k")).await.expect("k"),
            "deck"
        );
        assert_eq!(
            fake.requests(),
            [
                Request::Join {
                    secret: JoinWire::Passphrase(secret("p"))
                },
                Request::Join {
                    secret: JoinWire::Recovery(secret("k"))
                },
            ]
        );
    }

    #[tokio::test]
    async fn backends_grants_and_players_send_their_fields() {
        let fake = Fake::start(Script {
            replies: vec![
                ("backend_add_fs", Answer::Ok(Response::Done)),
                ("backend_add_s3", Answer::Ok(Response::Done)),
                ("grant_add", Answer::Ok(Response::Path("/g/cemu".into()))),
                ("players_add", Answer::Ok(Response::Warnings(vec![]))),
                ("confirm_first_sync", Answer::Ok(Response::Done)),
            ],
            ..Script::default()
        });
        backend_add_fs(&fake.link, "/sync").await.expect("fs");
        backend_add_s3(&fake.link, "https://e", "b", "auto", "AKID", secret("sk"))
            .await
            .expect("s3");
        assert_eq!(
            grant_add(&fake.link, "/g/cemu").await.expect("grant"),
            "/g/cemu"
        );
        players_add(&fake.link, "Ana").await.expect("player");
        confirm_first_sync(&fake.link).await.expect("confirm");
        assert_eq!(
            fake.requests(),
            [
                Request::BackendAddFs {
                    path: "/sync".into()
                },
                Request::BackendAddS3 {
                    endpoint: "https://e".into(),
                    bucket: "b".into(),
                    region: "auto".into(),
                    access_key_id: "AKID".into(),
                    secret: secret("sk"),
                },
                Request::GrantAdd {
                    path: "/g/cemu".into()
                },
                Request::PlayersAdd { name: "Ana".into() },
                Request::ConfirmFirstSync,
            ]
        );
    }

    #[tokio::test]
    async fn scan_and_accounts_map_map_their_answers() {
        let fake = Fake::start(Script {
            replies: vec![
                (
                    "scan",
                    Answer::Ok(Response::Scan(ScanReport {
                        api_version: lemusync_api::API_VERSION,
                        installs: vec![],
                        warnings: vec![],
                    })),
                ),
                (
                    "accounts_map",
                    Answer::Ok(Response::Map(lemusync_api::MapResult::NeedsChoice {
                        games: vec!["aa".into()],
                    })),
                ),
            ],
            ..Script::default()
        });
        assert_eq!(scan(&fake.link).await.expect("scan").installs.len(), 0);
        let out = accounts_map(&fake.link, "Ana", "cemu", "8001", MapChoiceDto::Replace)
            .await
            .expect("map");
        assert_eq!(
            out,
            MapOutcomeDto::NeedsChoice {
                games: vec!["aa".into()]
            }
        );
        assert_eq!(
            fake.requests()[1],
            Request::AccountsMap {
                player: "Ana".into(),
                emulator: "cemu".into(),
                account: "8001".into(),
                choice: MapChoiceWire::Replace,
            }
        );
    }

    #[tokio::test]
    async fn a_daemon_error_keeps_its_code_and_no_listener_is_not_running() {
        let fake = with("grant_add", Answer::Error(error_body("outside_home")));
        let err = grant_add(&fake.link, "/x").await.expect_err("error");
        assert!(matches!(&err, ConnectionState::Failed { code, .. } if code == "outside_home"));
        let dir = tempfile::tempdir().expect("tempdir");
        let nowhere = Link::at(dir.path().join("daemon.sock"));
        assert_eq!(scan(&nowhere).await, Err(ConnectionState::NotRunning));
    }

    #[tokio::test]
    async fn an_error_that_echoes_the_request_does_not_leak_the_secret() {
        let echo = |s: &str| {
            Answer::Error(ErrorBody {
                code: "bad_request".into(),
                message: format!("could not use {s} here"),
                detail: None,
            })
        };
        let fake = with("init", echo("hunter2-pass"));
        let err = init(&fake.link, secret("hunter2-pass"))
            .await
            .expect_err("e");
        let text = format!("{err:?}");
        assert!(!text.contains("hunter2-pass"), "{text}");
        assert!(text.contains(REDACTED));

        let fake = with("join", echo("RECOVERY-KEY"));
        let err = join_recovery(&fake.link, secret("RECOVERY-KEY"))
            .await
            .expect_err("e");
        assert!(!format!("{err:?}").contains("RECOVERY-KEY"));

        let fake = with("backend_add_s3", echo("s3-secret-key"));
        let err = backend_add_s3(
            &fake.link,
            "https://e",
            "b",
            "r",
            "AKID",
            secret("s3-secret-key"),
        )
        .await
        .expect_err("e");
        assert!(!format!("{err:?}").contains("s3-secret-key"));
    }

    #[tokio::test(start_paused = true)]
    async fn a_silent_daemon_times_out_as_failed() {
        let fake = with("init", Answer::Silent);
        let err = init(&fake.link, secret("p")).await.expect_err("timeout");
        assert!(matches!(err, ConnectionState::Failed { .. }), "{err:?}");
    }
}
