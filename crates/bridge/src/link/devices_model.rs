//! DTOs for the Devices screen (3d). No wire types, no serde, no secrets, no paths (B2). The test destructures every
//! struct without `..`, so a new field forces a review.

use lemusync_api::{DeviceInfo, DeviceSession};

/// A live lease a device holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceSessionDto {
    /// `emulator/game`.
    pub stream: String,
    pub player: String,
    pub game: String,
    /// Last renewal of the lease, ms since the epoch.
    pub since_ms: u64,
}

impl From<&DeviceSession> for DeviceSessionDto {
    fn from(s: &DeviceSession) -> Self {
        DeviceSessionDto {
            stream: s.stream.clone(),
            player: s.player.clone(),
            game: s.game.clone(),
            since_ms: s.since_ms,
        }
    }
}

/// One device of the repo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceDto {
    pub id: String,
    pub name: String,
    /// `None` for a record with no last-seen time (shown as unknown).
    pub last_seen_ms: Option<u64>,
    pub this_device: bool,
    pub sessions: Vec<DeviceSessionDto>,
}

impl From<&DeviceInfo> for DeviceDto {
    fn from(d: &DeviceInfo) -> Self {
        DeviceDto {
            id: d.id.clone(),
            name: d.name.clone(),
            last_seen_ms: d.last_seen_ms,
            this_device: d.this_device,
            sessions: d.sessions.iter().map(DeviceSessionDto::from).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // No `..` anywhere: a new field in a DTO fails to compile here (B2).
    #[test]
    fn no_dto_can_grow_a_field_unnoticed() {
        let DeviceSessionDto {
            stream: _,
            player: _,
            game: _,
            since_ms: _,
        } = DeviceSessionDto::from(&DeviceSession {
            stream: "cemu/aa".into(),
            player: "Ana".into(),
            game: "aa".into(),
            since_ms: 1,
        });
        let DeviceDto {
            id: _,
            name: _,
            last_seen_ms: _,
            this_device: _,
            sessions: _,
        } = DeviceDto::from(&DeviceInfo {
            id: "d".into(),
            name: "n".into(),
            last_seen_ms: None,
            this_device: false,
            sessions: vec![],
        });
    }
}
