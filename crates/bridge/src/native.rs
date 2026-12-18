//! `UniFFI` surface for Kotlin (Android) and Swift (iOS).

/// Returns `pong #<n>`, where `n` counts calls through both bindings.
#[uniffi::export]
#[must_use]
pub fn engine_ping() -> String {
    format!("pong #{}", crate::count_call())
}

/// A failure reported by Kotlin or Swift. The kinds let the tree adapter pick the `io::ErrorKind`
/// the host relies on; a secret value never appears here.
///
/// `Failed.detail` is for Kotlin/Swift logs only; Rust never forwards it. `Unexpected` is any
/// exception the foreign side did not map (`UniFFI` 0.32 no longer needs `handle_unknown_callback_error`; it derives
/// the behaviour from the `From<UnexpectedUniFFICallbackError>` impl).
#[derive(Clone, PartialEq, Eq, uniffi::Error)]
pub enum ForeignError {
    AlreadyExists,
    NotFound,
    Failed { detail: String },
    Unexpected,
}

impl From<uniffi::UnexpectedUniFFICallbackError> for ForeignError {
    fn from(_reason: uniffi::UnexpectedUniFFICallbackError) -> Self {
        Self::Unexpected
    }
}

// Hand-written: the derived `Debug` would print `detail`.
impl std::fmt::Debug for ForeignError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AlreadyExists => f.write_str("AlreadyExists"),
            Self::NotFound => f.write_str("NotFound"),
            Self::Failed { .. } => f.write_str("Failed"),
            Self::Unexpected => f.write_str("Unexpected"),
        }
    }
}

impl std::fmt::Display for ForeignError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AlreadyExists => f.write_str("already exists"),
            Self::NotFound => f.write_str("not found"),
            Self::Failed { .. } => f.write_str("failed"),
            Self::Unexpected => f.write_str("unexpected"),
        }
    }
}

impl std::error::Error for ForeignError {}

/// One document the foreign folder reports (mirrors `lemusync_host::Entry`).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ForeignEntry {
    pub path: String,
    pub size: u64,
    pub mtime_ms: i64,
    pub is_directory: bool,
}

/// The platform keystore, implemented in Kotlin (Android Keystore) or Swift (Keychain).
#[uniffi::export(with_foreign)]
pub trait ForeignSecrets: Send + Sync {
    /// `Ok(None)` for a missing secret; a decrypt or keystore failure is `Err`.
    ///
    /// Every Kotlin implementation wraps its whole body in try/catch and maps everything to
    /// `ForeignError`.
    fn get(&self, name: String) -> Result<Option<String>, ForeignError>;
    /// `value` crosses as a plain `String` (known limit: `UniFFI` does not zeroize it).
    fn set(&self, name: String, value: String) -> Result<(), ForeignError>;
    /// Idempotent.
    fn delete(&self, name: String) -> Result<(), ForeignError>;
}

/// The emulator's folder, implemented over SAF in Kotlin (same contract as `TreeFs`).
///
/// Every Kotlin implementation wraps its whole body in try/catch and maps everything to
/// `ForeignError`.
#[uniffi::export(with_foreign)]
pub trait ForeignTree: Send + Sync {
    /// `NotFound` only for a missing sub-path under a live root. A revoked grant, a
    /// `SecurityException` or an unreadable root must be `Failed`: never `NotFound`, never an
    /// empty list.
    fn list(&self, rel: String) -> Result<Vec<ForeignEntry>, ForeignError>;
    fn read(&self, rel: String) -> Result<Vec<u8>, ForeignError>;
    fn write_new(&self, rel: String, bytes: Vec<u8>) -> Result<(), ForeignError>;
    fn replace(&self, tmp: String, target: String) -> Result<(), ForeignError>;
    fn delete(&self, rel: String) -> Result<(), ForeignError>;
}

/// Starts the engine inside this app process (Android, D62). Idempotent. Kotlin calls it once
/// from `MainActivity`, after the TLS setup.
///
/// # Errors
/// A [`HostError`] code; see its variants.
#[uniffi::export]
#[allow(clippy::needless_pass_by_value)] // UniFFI hands owned values
pub fn host_start(
    files_dir: String,
    secrets: std::sync::Arc<dyn ForeignSecrets>,
    trees: std::collections::HashMap<String, std::sync::Arc<dyn ForeignTree>>,
) -> Result<(), crate::host::HostError> {
    crate::host::start_global(
        &files_dir,
        secrets,
        trees,
        lemusync_engine::KdfParams::DEFAULT,
    )
}

/// Stores the folder the user picked for `emulator`, mirrors it and grants the mirror.
///
/// # Errors
/// A [`HostError`] code; `Config` before `host_start`.
#[uniffi::export]
#[allow(clippy::needless_pass_by_value)] // UniFFI hands owned values
pub fn host_add_tree(
    emulator: String,
    tree: std::sync::Arc<dyn ForeignTree>,
) -> Result<(), crate::host::HostError> {
    crate::host::add_tree_global(&emulator, tree)
}
