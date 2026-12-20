//! `Doctor`, narrowed to the storage checks: Settings > Storage's "Test connection".
//! One short connection with a timeout, like `flows`. Spec: docs/specs/ui/app-shell.md.

use lemusync_api::{Request, Response};
use lemusync_ipc::IpcError;

use super::Link;
use super::calls::{CallError, connect, connection_from, exchange};
use super::doctor_model::{HealthCheckDto, STORAGE_CHECKS};
use super::flows::READ_TIMEOUT;
use super::model::ConnectionState;

/// The storage-relevant checks of the daemon's doctor report, in run order.
pub(crate) async fn doctor(link: &Link) -> Result<Vec<HealthCheckDto>, ConnectionState> {
    let mut client = connect(link).await?;
    match exchange(&mut client, Request::Doctor, READ_TIMEOUT)
        .await
        .map_err(CallError::into_state)?
    {
        Response::Doctor(r) => Ok(r
            .checks
            .iter()
            .filter(|c| STORAGE_CHECKS.contains(&c.name.as_str()))
            .map(HealthCheckDto::from)
            .collect()),
        _ => Err(connection_from(IpcError::Protocol)),
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::link::fake::{Answer, Fake, Script, error_body};
    use lemusync_api::{Check, DoctorReport};

    fn check(name: &str, ok: bool, code: Option<&str>) -> Check {
        Check {
            name: name.into(),
            ok,
            detail: "/home/x/secret path".into(),
            code: code.map(Into::into),
        }
    }

    #[tokio::test]
    async fn doctor_keeps_only_storage_checks_without_detail() {
        let fake = Fake::start(Script {
            replies: vec![(
                "doctor",
                Answer::Ok(Response::Doctor(DoctorReport {
                    api_version: lemusync_api::API_VERSION,
                    checks: vec![
                        check("keystore", true, None),
                        check("backend", false, Some("backend_auth")),
                        check("repo", false, Some("skipped")),
                        check("cemu folder", true, None),
                        check("daemon", true, None),
                    ],
                })),
            )],
            ..Script::default()
        });
        let got = doctor(&fake.link).await.expect("doctor");
        let rows: Vec<_> = got
            .iter()
            .map(|c| (c.name.as_str(), c.ok, c.code.as_deref()))
            .collect();
        assert_eq!(
            rows,
            [
                ("keystore", true, None),
                ("backend", false, Some("backend_auth")),
                ("repo", false, Some("skipped")),
            ]
        );
        assert_eq!(fake.requests().last(), Some(&Request::Doctor));
    }

    #[tokio::test]
    async fn an_error_response_is_a_coded_failure() {
        let fake = Fake::start(Script {
            replies: vec![("doctor", Answer::Error(error_body("backend_offline")))],
            ..Script::default()
        });
        match doctor(&fake.link).await {
            Err(ConnectionState::Failed { code, .. }) => assert_eq!(code, "backend_offline"),
            other => panic!("{other:?}"),
        }
    }

    #[tokio::test]
    async fn a_wrong_answer_is_a_protocol_failure() {
        let fake = Fake::start(Script {
            replies: vec![("doctor", Answer::Ok(Response::Done))],
            ..Script::default()
        });
        assert_eq!(doctor(&fake.link).await, Err(ConnectionState::NotRunning));
    }
}
