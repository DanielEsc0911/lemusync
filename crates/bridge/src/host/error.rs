//! Why the engine host could not start or run a folder step. Fixed codes only: the app shows
//! localized text by code, and nothing the foreign side said is forwarded (B2).

/// `engine_locked`, `bind_failed`, `config`, `secrets`, `tree`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Error)]
pub enum HostError {
    /// Another engine already holds this app's state.
    EngineLocked,
    /// The socket in the app's files folder could not be bound.
    BindFailed,
    /// A path, profile or config problem.
    Config,
    /// The keystore failed.
    Secrets,
    /// The emulator's folder failed or is unreadable.
    Tree,
}

impl HostError {
    /// The code the app maps to a string.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::EngineLocked => "engine_locked",
            Self::BindFailed => "bind_failed",
            Self::Config => "config",
            Self::Secrets => "secrets",
            Self::Tree => "tree",
        }
    }
}

impl std::fmt::Display for HostError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.code())
    }
}

impl std::error::Error for HostError {}

/// Counts of one Apply (D63).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FoldersReport {
    /// Files written into the emulator's folder.
    pub applied: u32,
    /// Files that could not be written this time (still pending).
    pub skipped: u32,
    /// Files the emulator changed meanwhile: its bytes were kept, both versions backed up.
    pub kept_emulator: u32,
    /// Folders that failed outright (revoked grant, unreadable). The counts above still hold.
    pub failed_trees: u32,
}
