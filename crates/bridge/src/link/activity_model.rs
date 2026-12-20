//! DTOs for the Activity screen (3d). No wire types, no serde, no secrets, no paths (B2). The test destructures every
//! struct without `..`, so a new field forces a review.

use lemusync_api::{ActivityEntry, ActivityKind};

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

#[cfg(test)]
mod tests {
    use super::*;

    // No `..` anywhere: a new field in a DTO fails to compile here (B2).
    #[test]
    fn no_dto_can_grow_a_field_unnoticed() {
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
