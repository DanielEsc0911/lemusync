//! Calls for first run and Join (3c): create or unlock the repo, add the storage, grant
//! folders, scan, add a player, map accounts and confirm the first sync. One short
//! connection each, with a timeout, like `flows`. Secrets arrive as [`Secret`]; calls that
//! carry one drop the daemon's error message entirely, keeping the code (B2).
//! Spec: docs/specs/security.md (Local IPC), docs/specs/ui/app-shell.md (Data flow).

use std::time::Duration;

use lemusync_api::{JoinWire, MapChoiceWire, Request, Response, Secret};
use lemusync_ipc::IpcError;

use super::Link;
use super::calls::{CallError, connect, connection_from, exchange};
use super::model::ConnectionState;
use super::setup_model::{InitDto, MapChoiceDto, MapOutcomeDto, ScanDto};

/// Calls that probe the storage or write a repo (`init`, `join`, `backend add s3`).
pub(crate) const PROBE_TIMEOUT: Duration = Duration::from_secs(120);
/// Small local reads and writes in the daemon.
pub(crate) const QUICK_TIMEOUT: Duration = Duration::from_secs(30);

/// Whether the daemon's text may reach the app. Calls that carry a secret never surface it
/// (B2): the daemon could echo the secret in any form (escaped, re-encoded), so the code
/// stays and the message is dropped; the app shows localized text by code.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Text {
    Keep,
    Drop,
}

fn scrub(state: ConnectionState, text: Text) -> ConnectionState {
    if text == Text::Keep {
        return state;
    }
    match state {
        ConnectionState::Failed { code, message: _ } => ConnectionState::Failed {
            code,
            message: String::new(),
        },
        ConnectionState::Refused { message: _ } => ConnectionState::Refused {
            message: String::new(),
        },
        ConnectionState::Connecting
        | ConnectionState::Online { .. }
        | ConnectionState::NotRunning
        | ConnectionState::Unsupported
        | ConnectionState::Unsafe => state,
    }
}

async fn one<T>(
    link: &Link,
    request: Request,
    limit: Duration,
    text: Text,
    pick: impl FnOnce(Response) -> Option<T>,
) -> Result<T, ConnectionState> {
    let run = async {
        let mut client = connect(link).await?;
        let response = exchange(&mut client, request, limit)
            .await
            .map_err(CallError::into_state)?;
        pick(response).ok_or_else(|| connection_from(IpcError::Protocol))
    };
    run.await.map_err(|e| scrub(e, text))
}

fn done(r: &Response) -> Option<()> {
    matches!(r, Response::Done).then_some(())
}

/// Creates the repo with a new passphrase; returns the device and the recovery key.
pub(crate) async fn init(link: &Link, passphrase: Secret) -> Result<InitDto, ConnectionState> {
    let request = Request::Init { passphrase };
    one(link, request, PROBE_TIMEOUT, Text::Drop, |r| match r {
        Response::Init { report, recovery } => {
            Some(InitDto::new(&report, recovery.expose().to_owned()))
        }
        _ => None,
    })
    .await
}

async fn join(link: &Link, secret: JoinWire) -> Result<String, ConnectionState> {
    let request = Request::Join { secret };
    one(link, request, PROBE_TIMEOUT, Text::Drop, |r| match r {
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
    join(link, JoinWire::Passphrase(passphrase)).await
}

/// Unlocks an existing repo with its recovery key; returns this device's name.
pub(crate) async fn join_recovery(link: &Link, key: Secret) -> Result<String, ConnectionState> {
    join(link, JoinWire::Recovery(key)).await
}

/// Uses a local folder as the storage.
pub(crate) async fn backend_add_fs(link: &Link, path: &str) -> Result<(), ConnectionState> {
    let request = Request::BackendAddFs { path: path.into() };
    one(link, request, QUICK_TIMEOUT, Text::Keep, |r| done(&r)).await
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
    let request = Request::BackendAddS3 {
        endpoint: endpoint.into(),
        bucket: bucket.into(),
        region: region.into(),
        access_key_id: access_key_id.into(),
        secret,
    };
    one(link, request, PROBE_TIMEOUT, Text::Drop, |r| done(&r)).await
}

/// Grants a folder; returns the path the daemon stored.
pub(crate) async fn grant_add(link: &Link, path: &str) -> Result<String, ConnectionState> {
    let request = Request::GrantAdd { path: path.into() };
    one(link, request, QUICK_TIMEOUT, Text::Keep, |r| match r {
        Response::Path(p) => Some(p),
        _ => None,
    })
    .await
}

/// Looks for emulator installs, accounts and saves.
pub(crate) async fn scan(link: &Link) -> Result<ScanDto, ConnectionState> {
    one(
        link,
        Request::Scan,
        PROBE_TIMEOUT,
        Text::Keep,
        |r| match r {
            Response::Scan(s) => Some(ScanDto::from(&s)),
            _ => None,
        },
    )
    .await
}

/// Adds a player.
pub(crate) async fn players_add(link: &Link, name: &str) -> Result<(), ConnectionState> {
    let request = Request::PlayersAdd { name: name.into() };
    one(link, request, QUICK_TIMEOUT, Text::Keep, |r| {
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
    one(link, request, PROBE_TIMEOUT, Text::Keep, |r| match r {
        Response::Map(m) => Some(MapOutcomeDto::from(&m)),
        _ => None,
    })
    .await
}

/// Tells the daemon the user confirmed the first sync on this device. The engine only
/// records a timestamp (`confirm_first_sync` = one `set_meta`) and answers at once; the
/// sync itself runs later. The 120 s limit is slack for a loaded machine, not for work.
pub(crate) async fn confirm_first_sync(link: &Link) -> Result<(), ConnectionState> {
    one(
        link,
        Request::ConfirmFirstSync,
        PROBE_TIMEOUT,
        Text::Keep,
        |r| done(&r),
    )
    .await
}

// The link tests drive a fake daemon over a Unix socket; Windows IPC is Phase 2 Task 11.
#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::link::fake::{Answer, Fake, Script, error_body};
    use lemusync_api::{ErrorBody, InitReport, ScanReport};
    use zeroize::Zeroizing;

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

    fn echo(s: &str) -> Answer<Response> {
        Answer::Error(ErrorBody {
            code: "bad_request".into(),
            message: format!("could not use {s} here"),
            detail: None,
        })
    }

    fn assert_dropped(err: &ConnectionState, parts: &[&str]) {
        let text = format!("{err:?}");
        assert!(
            matches!(err, ConnectionState::Failed { code, message }
                if code == "bad_request" && message.is_empty()),
            "{text}"
        );
        // The code is ours ("bad_request"); a 1-char secret would match it, so check the
        // text of the state without the code.
        for p in parts {
            assert!(
                !text.replace("bad_request", "").contains(p),
                "{p} in {text}"
            );
        }
    }

    #[tokio::test]
    async fn secret_calls_never_surface_the_daemon_message() {
        // plain, JSON-escaped, non-ASCII and one character.
        for pw in [
            "hunter2-pass",
            "p\"w\\x",
            "contrase\u{f1}a-\u{e9}-\u{65e5}\u{672c}",
            "q",
        ] {
            let escaped = pw.replace('\\', "\\\\").replace('"', "\\\"");
            for shown in [pw.to_owned(), escaped] {
                let fake = with("init", echo(&shown));
                let err = init(&fake.link, secret(pw)).await;
                assert_dropped(&err.expect_err("e"), &[pw]);

                let fake = with("join", echo(&shown));
                let err = join_passphrase(&fake.link, secret(pw)).await;
                assert_dropped(&err.expect_err("e"), &[pw]);

                let fake = with("join", echo(&shown));
                let err = join_recovery(&fake.link, secret(pw)).await;
                assert_dropped(&err.expect_err("e"), &[pw]);

                let fake = with("backend_add_s3", echo(&shown));
                let err = backend_add_s3(&fake.link, "https://e", "b", "r", "AKID", secret(pw));
                assert_dropped(&err.await.expect_err("e"), &[pw]);
            }
        }
    }

    #[test]
    fn a_refusal_of_a_secret_call_drops_its_message_but_other_calls_keep_it() {
        let refused = ConnectionState::Refused {
            message: "echo hunter2".into(),
        };
        assert_eq!(
            scrub(refused.clone(), Text::Drop),
            ConnectionState::Refused {
                message: String::new()
            }
        );
        assert_eq!(scrub(refused.clone(), Text::Keep), refused);
    }

    #[test]
    fn debug_of_the_states_and_dtos_holds_no_secret() {
        use crate::link::setup_model::{InitDto, MapOutcomeDto};
        const S: &str = "SECRET-VALUE-42";
        let states = [
            ConnectionState::Connecting,
            ConnectionState::Online {
                daemon_version: "1".into(),
            },
            ConnectionState::NotRunning,
            ConnectionState::Unsupported,
            ConnectionState::Unsafe,
            ConnectionState::Refused {
                message: String::new(),
            },
            ConnectionState::Failed {
                code: "c".into(),
                message: String::new(),
            },
        ];
        for st in &states {
            assert!(!format!("{st:?}").contains(S));
        }
        let init = InitDto::new(&report(), S.into());
        assert!(!format!("{init:?}").contains(S));
        let map = MapOutcomeDto::NeedsChoice {
            games: vec!["aa".into()],
        };
        assert!(!format!("{map:?}").contains(S));
    }

    #[tokio::test(start_paused = true)]
    async fn a_silent_daemon_times_out_as_failed() {
        let fake = with("init", Answer::Silent);
        let err = init(&fake.link, secret("p")).await.expect_err("timeout");
        assert!(matches!(err, ConnectionState::Failed { .. }), "{err:?}");
    }
}
