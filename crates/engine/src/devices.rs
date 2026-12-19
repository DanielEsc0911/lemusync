//! The devices of a repo: who has joined, when each was last seen, who is playing what
//! (devices spec, D68). Read-only for the others; each device refreshes only its own record.

use lemusync_api::{API_VERSION, LeaseInfo};

use crate::repo::{DEVICE_FORMAT, DeviceRecord};
use crate::{Engine, EngineError, now_ms};

/// Devices report (engine shape; the wire struct lands with the protocol task).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DevicesReport {
    pub api_version: u32,
    pub devices: Vec<DeviceInfo>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceInfo {
    pub id: String,
    pub name: String,
    /// `None` for a `format: 1` record (shown as unknown).
    pub last_seen_ms: Option<u64>,
    pub this_device: bool,
    pub sessions: Vec<DeviceSession>,
}

/// A live lease held by a device. `since_ms` is approximate: the lease's last renewal, not
/// the session start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceSession {
    /// `emulator/game`.
    pub stream: String,
    pub player: String,
    pub game: String,
    pub since_ms: u64,
}

/// Joins records with live leases; this device first, then by name.
fn build(records: Vec<DeviceRecord>, leases: &[LeaseInfo], me: &str) -> Vec<DeviceInfo> {
    let mut out: Vec<DeviceInfo> = records
        .into_iter()
        .map(|r| {
            let id = r.id.to_string();
            let sessions = leases
                .iter()
                .filter(|l| l.live && l.device_id == id)
                .map(|l| DeviceSession {
                    stream: format!("{}/{}", l.emulator, l.game),
                    player: l.player.clone(),
                    game: l.game.clone(),
                    since_ms: u64::try_from(l.renewed_at_ms).unwrap_or(0),
                })
                .collect();
            DeviceInfo {
                this_device: id == me,
                id,
                name: r.name,
                last_seen_ms: r.last_seen_ms,
                sessions,
            }
        })
        .collect();
    out.sort_by(|a, b| {
        b.this_device
            .cmp(&a.this_device)
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.id.cmp(&b.id))
    });
    out
}

impl Engine {
    /// Every device of the repo with its live sessions.
    ///
    /// # Errors
    /// Storage errors; `NotSetUp` without a repo.
    pub async fn devices(&mut self) -> Result<DevicesReport, EngineError> {
        self.ensure_repo().await?;
        let records = self.repo_ref()?.list_devices().await?;
        let (leases, _) = self.lease_status().await?;
        Ok(DevicesReport {
            api_version: API_VERSION,
            devices: build(records, &leases, &self.device_id().to_string()),
        })
    }

    /// Stamps this device's record with the current time (one small encrypted write).
    /// Keeps the original `created_at`; a missing record is recreated.
    ///
    /// # Errors
    /// Storage errors; `NotSetUp` without a repo.
    pub async fn refresh_last_seen(&self) -> Result<(), EngineError> {
        let repo = self.repo_ref()?;
        let id = self.device_id();
        let now = now_ms();
        // Only a record this build can read is refreshed. A missing, unreadable or newer one
        // is left alone: init/join create records, and a refresh must never resurrect a removed
        // device or downgrade a newer format (D68, B3).
        let Some(old) = repo.get_device(&id).await else {
            tracing::debug!("device refresh skipped: own record missing or unreadable");
            return Ok(());
        };
        let record = DeviceRecord {
            format: DEVICE_FORMAT,
            name: self.config.device.name.clone(),
            last_seen_ms: Some(now),
            ..old
        };
        repo.refresh_device(&record).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lemusync_core::DeviceId;

    fn rec(id: DeviceId, name: &str) -> DeviceRecord {
        DeviceRecord {
            format: 2,
            id,
            name: name.into(),
            created_at: 1,
            last_seen_ms: Some(5),
        }
    }

    fn lease(id: &DeviceId, live: bool) -> LeaseInfo {
        LeaseInfo {
            player: "P".into(),
            emulator: "cemu".into(),
            game: "g".into(),
            device_id: id.to_string(),
            device: "x".into(),
            renewed_at_ms: 9,
            live,
            ours: false,
        }
    }

    #[test]
    fn this_device_first_and_only_live_leases_are_sessions() {
        let a = DeviceId(crate::new_version_id().unwrap());
        let b = DeviceId(crate::new_version_id().unwrap());
        let out = build(
            vec![rec(a, "zed"), rec(b, "amy")],
            &[lease(&a, true), lease(&b, false)],
            &a.to_string(),
        );
        assert_eq!(out[0].name, "zed");
        assert!(out[0].this_device);
        assert_eq!(out[0].sessions.len(), 1);
        assert_eq!(out[0].sessions[0].stream, "cemu/g");
        assert_eq!(out[1].sessions.len(), 0);
    }
}
