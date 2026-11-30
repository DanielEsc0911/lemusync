//! `UniFFI` surface for Kotlin (Android) and Swift (iOS).

/// Returns `pong #<n>`, where `n` counts calls through both bindings.
#[uniffi::export]
#[must_use]
pub fn engine_ping() -> String {
    format!("pong #{}", crate::count_call())
}

/// A failure reported by Kotlin or Swift. The kinds let the tree adapter pick the `io::ErrorKind`
/// the host relies on; a secret value never appears here.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Error)]
pub enum ForeignError {
    AlreadyExists,
    NotFound,
    Failed { message: String },
}

impl std::fmt::Display for ForeignError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AlreadyExists => f.write_str("already exists"),
            Self::NotFound => f.write_str("not found"),
            Self::Failed { message } => f.write_str(message),
        }
    }
}

impl std::error::Error for ForeignError {}

/// One file the foreign folder reports (mirrors `lemusync_host::Entry`).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ForeignEntry {
    pub path: String,
    pub size: u64,
    pub mtime_ms: i64,
}

/// The platform keystore, implemented in Kotlin (Android Keystore) or Swift (Keychain).
#[uniffi::export(with_foreign)]
pub trait ForeignSecrets: Send + Sync {
    /// `Ok(None)` only when the secret does not exist; a decrypt or keystore failure is `Err`.
    fn get(&self, name: String) -> Result<Option<String>, ForeignError>;
    fn set(&self, name: String, value: String) -> Result<(), ForeignError>;
    /// Idempotent.
    fn delete(&self, name: String) -> Result<(), ForeignError>;
}

/// The emulator's folder, implemented over SAF in Kotlin (same contract as `TreeFs`).
#[uniffi::export(with_foreign)]
pub trait ForeignTree: Send + Sync {
    fn list(&self, rel: String) -> Result<Vec<ForeignEntry>, ForeignError>;
    fn read(&self, rel: String) -> Result<Vec<u8>, ForeignError>;
    fn write_new(&self, rel: String, bytes: Vec<u8>) -> Result<(), ForeignError>;
    fn replace(&self, tmp: String, target: String) -> Result<(), ForeignError>;
    fn delete(&self, rel: String) -> Result<(), ForeignError>;
}
