//! DTOs for the config calls (3d). No wire types, no serde, no secrets, no paths (B2). The test destructures every
//! struct without `..`, so a new field forces a review.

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
        let ConfigEntryDto {
            key: _,
            value: ConfigValueDto { json: _ },
        } = ConfigEntryDto {
            key: "ui.theme".into(),
            value: ConfigValueDto::from_json(&serde_json::json!("dark")),
        };
    }
}
