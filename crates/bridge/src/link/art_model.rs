//! DTOs for the art calls (game-art spec). Image paths are the app's own cache files, which
//! Dart needs for `Image.file`; the art root and URLs never cross. The test destructures every
//! struct without `..`, so a new field forces a review (B2).

use lemusync_engine::art::{ArtFetchReport, ArtItem, ArtListing, Orientation};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArtOrientationDto {
    Horizontal,
    Vertical,
}

impl From<Orientation> for ArtOrientationDto {
    fn from(o: Orientation) -> Self {
        match o {
            Orientation::Horizontal => ArtOrientationDto::Horizontal,
            Orientation::Vertical => ArtOrientationDto::Vertical,
        }
    }
}

/// How many images a fetch got, found missing, or failed to get.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArtFetchDto {
    pub fetched: u32,
    pub missing: u32,
    pub failed: u32,
}

impl From<&ArtFetchReport> for ArtFetchDto {
    fn from(r: &ArtFetchReport) -> Self {
        let n = |len: usize| u32::try_from(len).unwrap_or(u32::MAX);
        ArtFetchDto {
            fetched: n(r.fetched.len()),
            missing: n(r.missing.len()),
            failed: n(r.failed.len()),
        }
    }
}

/// One image on disk: a candidate id or `custom`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArtItemDto {
    pub id: String,
    pub orientation: ArtOrientationDto,
    pub width: u32,
    pub height: u32,
    pub path: String,
}

impl From<&ArtItem> for ArtItemDto {
    fn from(i: &ArtItem) -> Self {
        ArtItemDto {
            id: i.id.clone(),
            orientation: i.orientation.into(),
            width: i.width,
            height: i.height,
            path: i.path.to_string_lossy().into_owned(),
        }
    }
}

/// What the picker shows for one game. `download` is `art.download`: `None` = not asked yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArtListingDto {
    pub selected: Option<String>,
    pub download: Option<bool>,
    /// Horizontal images first.
    pub items: Vec<ArtItemDto>,
}

impl ArtListingDto {
    pub(crate) fn new(l: &ArtListing, download: Option<bool>) -> Self {
        ArtListingDto {
            selected: l.selected.clone(),
            download,
            items: l.items.iter().map(ArtItemDto::from).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // No `..` anywhere: a new field fails to compile here (B2).
    #[test]
    fn no_dto_can_grow_a_field_unnoticed() {
        let ArtFetchDto {
            fetched: _,
            missing: _,
            failed: _,
        } = ArtFetchDto::from(&ArtFetchReport::default());
        let ArtListingDto {
            selected: _,
            download: _,
            items: _,
        } = ArtListingDto {
            selected: None,
            download: None,
            items: vec![],
        };
        let ArtItemDto {
            id: _,
            orientation: _,
            width: _,
            height: _,
            path: _,
        } = ArtItemDto {
            id: "custom".into(),
            orientation: ArtOrientationDto::Horizontal,
            width: 1,
            height: 1,
            path: String::new(),
        };
    }
}
