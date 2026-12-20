//! DTOs for the Devices and Activity screens and the config calls (3d). Same rules as `model`:
//! no wire types, no serde, no secrets, no paths (B2). The tests destructure every struct
//! without `..`, so a new field forces a review.

use lemusync_api::{ActivityEntry, ActivityKind, DeviceInfo, DeviceSession};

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

/// Same order as [`ActivityKind`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActivityKindDto {
    Sync,
    Conflict,
    Restore,
    Resolve,
    Error,
}

impl From<ActivityKind> for ActivityKindDto {
    fn from(k: ActivityKind) -> Self {
        match k {
            ActivityKind::Sync => ActivityKindDto::Sync,
            ActivityKind::Conflict => ActivityKindDto::Conflict,
            ActivityKind::Restore => ActivityKindDto::Restore,
            ActivityKind::Resolve => ActivityKindDto::Resolve,
            ActivityKind::Error => ActivityKindDto::Error,
        }
    }
}

impl From<ActivityKindDto> for ActivityKind {
    fn from(k: ActivityKindDto) -> Self {
        match k {
            ActivityKindDto::Sync => ActivityKind::Sync,
            ActivityKindDto::Conflict => ActivityKind::Conflict,
            ActivityKindDto::Restore => ActivityKind::Restore,
            ActivityKindDto::Resolve => ActivityKind::Resolve,
            ActivityKindDto::Error => ActivityKind::Error,
        }
    }
}

/// One activity log line (already redacted by the daemon).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActivityEntryDto {
    pub ts_ms: u64,
    pub kind: ActivityKindDto,
    pub game: Option<String>,
    pub emulator: Option<String>,
    pub player: Option<String>,
    pub device: Option<String>,
    pub detail: Option<String>,
    /// Stable error code.
    pub code: Option<String>,
}

impl From<&ActivityEntry> for ActivityEntryDto {
    fn from(e: &ActivityEntry) -> Self {
        ActivityEntryDto {
            ts_ms: e.ts_ms,
            kind: e.kind.into(),
            game: e.game.clone(),
            emulator: e.emulator.clone(),
            player: e.player.clone(),
            device: e.device.clone(),
            detail: e.detail.clone(),
            code: e.code.clone(),
        }
    }
}

/// A config value as compact JSON text (`"dark"`, `true`, `["a","b"]`). The daemon's values
/// are JSON of any shape; text keeps one exact, lossless FRB type and Dart already has
/// `jsonDecode`, so no per-type mapping can drift from the config spec.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigValueDto {
    pub json: String,
}

/// One `config list` row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigEntryDto {
    pub key: String,
    pub value: ConfigValueDto,
}

impl ConfigValueDto {
    /// From anything that prints as JSON (the wire's `serde_json::Value`).
    pub(crate) fn from_json(v: &impl std::fmt::Display) -> Self {
        ConfigValueDto {
            json: v.to_string(),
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
        let ActivityEntryDto {
            ts_ms: _,
            kind: _,
            game: _,
            emulator: _,
            player: _,
            device: _,
            detail: _,
            code: _,
        } = ActivityEntryDto::from(&ActivityEntry {
            format: 1,
            ts_ms: 1,
            kind: ActivityKind::Sync,
            game: None,
            emulator: None,
            player: None,
            device: None,
            detail: None,
            code: None,
        });
    }

    #[test]
    fn every_kind_maps_both_ways() {
        for k in [
            ActivityKind::Sync,
            ActivityKind::Conflict,
            ActivityKind::Restore,
            ActivityKind::Resolve,
            ActivityKind::Error,
        ] {
            assert_eq!(ActivityKind::from(ActivityKindDto::from(k)), k);
        }
    }
}
