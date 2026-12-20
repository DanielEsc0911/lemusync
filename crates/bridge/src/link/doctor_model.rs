//! DTOs for the storage health probe (3d). Only the storage-relevant checks and only
//! name, verdict and stable code: no detail text (it can hold provider text or paths, B2).
//! The test destructures every struct without `..`, so a new field forces a review.

use lemusync_api::Check;

/// The doctor checks that speak about storage, in run order.
pub(crate) const STORAGE_CHECKS: [&str; 3] = ["keystore", "backend", "repo"];

/// One storage health check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HealthCheckDto {
    /// `keystore`, `backend` or `repo`.
    pub name: String,
    pub ok: bool,
    /// Failed checks: the stable error code (`backend_auth`, `skipped`...).
    pub code: Option<String>,
}

impl From<&Check> for HealthCheckDto {
    fn from(c: &Check) -> Self {
        HealthCheckDto {
            name: c.name.clone(),
            ok: c.ok,
            code: c.code.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // No `..` anywhere: a new field in a DTO fails to compile here (B2).
    #[test]
    fn no_dto_can_grow_a_field_unnoticed() {
        let HealthCheckDto {
            name: _,
            ok: _,
            code: _,
        } = HealthCheckDto::from(&Check {
            name: "backend".into(),
            ok: false,
            detail: "secret provider text".into(),
            code: Some("backend_auth".into()),
        });
    }
}
