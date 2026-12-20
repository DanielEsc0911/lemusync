//! `Devices`: the repo's devices with their live sessions. One short connection with a
//! timeout, like `flows`. Spec: docs/specs/ui/devices.md.

use lemusync_api::{Request, Response};
use lemusync_ipc::IpcError;

use super::Link;
use super::activity_model::DeviceDto;
use super::calls::{connect, connection_from, exchange};
use super::flows::READ_TIMEOUT;
use super::model::ConnectionState;

/// Every device of the repo, this device first.
pub(crate) async fn devices(link: &Link) -> Result<Vec<DeviceDto>, ConnectionState> {
    let mut client = connect(link).await?;
    match exchange(&mut client, Request::Devices, READ_TIMEOUT)
        .await
        .map_err(super::calls::CallError::into_state)?
    {
        Response::Devices(r) => Ok(r.devices.iter().map(DeviceDto::from).collect()),
        _ => Err(connection_from(IpcError::Protocol)),
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::link::fake::{Answer, Fake, Script, error_body};
    use lemusync_api::{DeviceInfo, DeviceSession, DevicesReport};

    fn report() -> DevicesReport {
        DevicesReport {
            api_version: lemusync_api::API_VERSION,
            devices: vec![DeviceInfo {
                id: "dev-1".into(),
                name: "deck".into(),
                last_seen_ms: Some(5),
                this_device: true,
                sessions: vec![DeviceSession {
                    stream: "cemu/aa".into(),
                    player: "Ana".into(),
                    game: "aa".into(),
                    since_ms: 9,
                }],
            }],
        }
    }

    #[tokio::test]
    async fn devices_returns_the_report() {
        let fake = Fake::start(Script {
            replies: vec![("devices", Answer::Ok(Response::Devices(report())))],
            ..Script::default()
        });
        let got = devices(&fake.link).await.expect("devices");
        assert_eq!(got.len(), 1);
        let d = &got[0];
        assert_eq!((d.id.as_str(), d.name.as_str()), ("dev-1", "deck"));
        assert_eq!((d.last_seen_ms, d.this_device), (Some(5), true));
        assert_eq!(d.sessions[0].stream, "cemu/aa");
        assert_eq!(d.sessions[0].since_ms, 9);
        assert_eq!(fake.requests().last(), Some(&Request::Devices));
    }

    #[tokio::test]
    async fn an_error_response_is_a_coded_failure() {
        let fake = Fake::start(Script {
            replies: vec![("devices", Answer::Error(error_body("no_repo")))],
            ..Script::default()
        });
        match devices(&fake.link).await {
            Err(ConnectionState::Failed { code, .. }) => assert_eq!(code, "no_repo"),
            other => panic!("{other:?}"),
        }
    }

    #[tokio::test]
    async fn a_wrong_answer_is_a_protocol_failure() {
        let fake = Fake::start(Script {
            replies: vec![("devices", Answer::Ok(Response::Done))],
            ..Script::default()
        });
        assert_eq!(devices(&fake.link).await, Err(ConnectionState::NotRunning));
    }
}
