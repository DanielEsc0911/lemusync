//! Folder steps of the Android engine host for Dart (D62, D63). Android only in practice: on
//! desktop the host never starts, so both calls answer `HostError::Config`.
//! Spec: docs/specs/platforms/android.md §Folder access.

pub use crate::host::{FoldersReport, HostError};

/// How many saves wait to be written into the emulators' folders. A count only: the app says
/// "N saves are ready for Dolphin", never paths.
///
/// # Errors
/// `HostError::Tree` when a mirror cannot be read; `Config` when the host is not running.
pub async fn folders_pending() -> Result<u32, HostError> {
    crate::host::hosted()
        .ok_or(HostError::Config)?
        .pending()
        .await
}

/// Apply: writes the mirrored saves into the emulators' folders. Only from an explicit user
/// action that said "close the emulator first". Waits for a running sync to finish.
///
/// # Errors
/// `HostError::Tree` when a folder cannot be written; `Config` when the host is not running.
pub async fn folders_apply() -> Result<FoldersReport, HostError> {
    crate::host::hosted()
        .ok_or(HostError::Config)?
        .apply()
        .await
}
