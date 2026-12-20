//! `config get/list/set/unset` for the app's own keys (`ui.*`, `notifications.*`). One short
//! connection each, with a timeout. The daemon validates; a refusal comes back as
//! `Failed { code, .. }`. Spec: docs/specs/config-and-cli.md (Config file).

use lemusync_api::{ConfigOp, Request, Response};
use lemusync_ipc::IpcError;

use super::Link;
use super::calls::{CallError, connect, connection_from, exchange};
use super::config_model::{ConfigEntryDto, ConfigValueDto};
use super::flows::READ_TIMEOUT;
use super::model::ConnectionState;

async fn one(link: &Link, op: ConfigOp) -> Result<Response, ConnectionState> {
    let mut client = connect(link).await?;
    exchange(&mut client, Request::Config(op), READ_TIMEOUT)
        .await
        .map_err(CallError::into_state)
}

pub(crate) async fn get(link: &Link, key: &str) -> Result<ConfigValueDto, ConnectionState> {
    match one(link, ConfigOp::Get { key: key.into() }).await? {
        Response::ConfigValue(v) => Ok(ConfigValueDto::from_json(&v)),
        _ => Err(connection_from(IpcError::Protocol)),
    }
}

pub(crate) async fn list(link: &Link) -> Result<Vec<ConfigEntryDto>, ConnectionState> {
    match one(link, ConfigOp::List).await? {
        Response::ConfigValues(m) => Ok(m
            .iter()
            .map(|(key, v)| ConfigEntryDto {
                key: key.clone(),
                value: ConfigValueDto::from_json(v),
            })
            .collect()),
        _ => Err(connection_from(IpcError::Protocol)),
    }
}

pub(crate) async fn set(
    link: &Link,
    key: &str,
    values: Vec<String>,
) -> Result<(), ConnectionState> {
    let op = ConfigOp::Set {
        key: key.into(),
        values,
    };
    match one(link, op).await? {
        Response::Done => Ok(()),
        _ => Err(connection_from(IpcError::Protocol)),
    }
}

pub(crate) async fn unset(link: &Link, key: &str) -> Result<(), ConnectionState> {
    match one(link, ConfigOp::Unset { key: key.into() }).await? {
        Response::Done => Ok(()),
        _ => Err(connection_from(IpcError::Protocol)),
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::link::fake::{Answer, Fake, Script, error_body};
    use std::collections::BTreeMap;

    fn script(replies: Vec<(&'static str, Answer<Response>)>) -> Script {
        Script {
            replies,
            ..Script::default()
        }
    }

    #[tokio::test]
    async fn set_then_get_round_trips_through_the_daemon() {
        let fake = Fake::start(script(vec![
            ("config_set", Answer::Ok(Response::Done)),
            (
                "config_get",
                Answer::Ok(Response::ConfigValue(serde_json::json!("dark"))),
            ),
        ]));
        set(&fake.link, "ui.theme", vec!["dark".into()])
            .await
            .expect("set");
        let got = get(&fake.link, "ui.theme").await.expect("get");
        assert_eq!(got.json, "\"dark\"");
        assert_eq!(
            fake.requests(),
            [
                Request::Config(ConfigOp::Set {
                    key: "ui.theme".into(),
                    values: vec!["dark".into()]
                }),
                Request::Config(ConfigOp::Get {
                    key: "ui.theme".into()
                }),
            ]
        );
    }

    #[tokio::test]
    async fn list_and_unset() {
        let mut map = BTreeMap::new();
        map.insert("notifications.enabled".to_string(), serde_json::json!(true));
        map.insert("ui.theme".to_string(), serde_json::json!("system"));
        let fake = Fake::start(script(vec![
            ("config_list", Answer::Ok(Response::ConfigValues(map))),
            ("config_unset", Answer::Ok(Response::Done)),
        ]));
        let rows = list(&fake.link).await.expect("list");
        let rows: Vec<(&str, &str)> = rows
            .iter()
            .map(|r| (r.key.as_str(), r.value.json.as_str()))
            .collect();
        assert_eq!(
            rows,
            [
                ("notifications.enabled", "true"),
                ("ui.theme", "\"system\"")
            ]
        );
        unset(&fake.link, "ui.theme").await.expect("unset");
        assert_eq!(
            fake.requests().last(),
            Some(&Request::Config(ConfigOp::Unset {
                key: "ui.theme".into()
            }))
        );
    }

    #[tokio::test]
    async fn a_refused_value_is_a_coded_failure() {
        let fake = Fake::start(script(vec![(
            "config_set",
            Answer::Error(error_body("config_invalid")),
        )]));
        match set(&fake.link, "ui.theme", vec!["neon".into()]).await {
            Err(ConnectionState::Failed { code, .. }) => assert_eq!(code, "config_invalid"),
            other => panic!("{other:?}"),
        }
    }

    #[tokio::test]
    async fn a_wrong_answer_is_a_protocol_failure() {
        let wrong = || {
            Answer::Ok(Response::Devices(lemusync_api::DevicesReport {
                api_version: lemusync_api::API_VERSION,
                devices: vec![],
            }))
        };
        let fake = Fake::start(script(vec![
            ("config_get", wrong()),
            ("config_list", wrong()),
            ("config_set", wrong()),
            ("config_unset", wrong()),
        ]));
        let nr = |s: ConnectionState| s == ConnectionState::NotRunning;
        assert!(nr(get(&fake.link, "ui.theme").await.unwrap_err()));
        assert!(nr(list(&fake.link).await.unwrap_err()));
        assert!(nr(set(&fake.link, "ui.theme", vec![]).await.unwrap_err()));
        assert!(nr(unset(&fake.link, "ui.theme").await.unwrap_err()));
    }
}
