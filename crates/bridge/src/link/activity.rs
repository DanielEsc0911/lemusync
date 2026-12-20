//! `Activity`: the daemon's local activity log, newest first. One short connection with a
//! timeout. Spec: docs/specs/ui/activity.md.

use lemusync_api::{Request, Response};
use lemusync_ipc::IpcError;

use super::Link;
use super::activity_model::{ActivityEntryDto, ActivityKindDto};
use super::calls::{CallError, connect, connection_from, exchange};
use super::flows::READ_TIMEOUT;
use super::model::ConnectionState;

/// The daemon accepts 1 to 1000 entries; the link clamps so a caller never gets `usage`.
const MAX_LIMIT: u32 = 1000;

/// Entries at or after `since_ms`, of one `kind` when given, newest first.
pub(crate) async fn activity(
    link: &Link,
    limit: u32,
    since_ms: Option<u64>,
    kind: Option<ActivityKindDto>,
) -> Result<Vec<ActivityEntryDto>, ConnectionState> {
    let request = Request::Activity {
        limit: limit.clamp(1, MAX_LIMIT),
        since_ms,
        kind: kind.map(Into::into),
    };
    let mut client = connect(link).await?;
    match exchange(&mut client, request, READ_TIMEOUT)
        .await
        .map_err(CallError::into_state)?
    {
        Response::Activity(r) => Ok(r.entries.iter().map(ActivityEntryDto::from).collect()),
        _ => Err(connection_from(IpcError::Protocol)),
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::link::fake::{Answer, Fake, Script, error_body};
    use lemusync_api::{ActivityEntry, ActivityKind, ActivityReport};

    fn entry(ts_ms: u64) -> ActivityEntry {
        ActivityEntry {
            format: 1,
            ts_ms,
            kind: ActivityKind::Conflict,
            game: Some("aa".into()),
            emulator: Some("cemu".into()),
            player: Some("Ana".into()),
            device: Some("deck".into()),
            detail: Some("two heads".into()),
            code: Some("conflict".into()),
        }
    }

    fn script(a: Answer<Response>) -> Script {
        Script {
            replies: vec![("activity", a)],
            ..Script::default()
        }
    }

    #[tokio::test]
    async fn activity_returns_entries_and_sends_the_filters() {
        let report = ActivityReport {
            api_version: lemusync_api::API_VERSION,
            entries: vec![entry(8), entry(7)],
        };
        let fake = Fake::start(script(Answer::Ok(Response::Activity(report))));
        let got = activity(&fake.link, 50, Some(7), Some(ActivityKindDto::Conflict))
            .await
            .expect("activity");
        assert_eq!(got.len(), 2);
        let e = &got[0];
        assert_eq!(e.ts_ms, 8);
        assert_eq!(e.kind, ActivityKindDto::Conflict);
        assert_eq!(e.game.as_deref(), Some("aa"));
        assert_eq!(e.emulator.as_deref(), Some("cemu"));
        assert_eq!(e.player.as_deref(), Some("Ana"));
        assert_eq!(e.device.as_deref(), Some("deck"));
        assert_eq!(e.detail.as_deref(), Some("two heads"));
        assert_eq!(e.code.as_deref(), Some("conflict"));
        assert_eq!(
            fake.requests().last(),
            Some(&Request::Activity {
                limit: 50,
                since_ms: Some(7),
                kind: Some(ActivityKind::Conflict)
            })
        );
    }

    #[tokio::test]
    async fn the_limit_is_clamped_to_what_the_daemon_accepts() {
        let report = ActivityReport {
            api_version: lemusync_api::API_VERSION,
            entries: vec![],
        };
        let fake = Fake::start(script(Answer::Ok(Response::Activity(report))));
        activity(&fake.link, 0, None, None).await.expect("low");
        activity(&fake.link, 5000, None, None).await.expect("high");
        let limits: Vec<u32> = fake
            .requests()
            .iter()
            .filter_map(|r| match r {
                Request::Activity { limit, .. } => Some(*limit),
                _ => None,
            })
            .collect();
        assert_eq!(limits, [1, 1000]);
    }

    #[tokio::test]
    async fn an_error_response_is_a_coded_failure() {
        let fake = Fake::start(script(Answer::Error(error_body("usage"))));
        match activity(&fake.link, 10, None, None).await {
            Err(ConnectionState::Failed { code, .. }) => assert_eq!(code, "usage"),
            other => panic!("{other:?}"),
        }
    }

    #[tokio::test]
    async fn a_wrong_answer_is_a_protocol_failure() {
        let fake = Fake::start(script(Answer::Ok(Response::Done)));
        assert_eq!(
            activity(&fake.link, 10, None, None).await,
            Err(ConnectionState::NotRunning)
        );
    }
}
