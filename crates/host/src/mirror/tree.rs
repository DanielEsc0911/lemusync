//! The emulator's folder as the host sees it, and the checks on what it reports.

use std::io;

/// Entries per `list` call before the run fails (a runaway or hostile provider).
pub const MAX_ENTRIES: usize = 10_000;
/// Bytes per file before the run fails, unless the profile's `max_file_mb` is smaller.
pub const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;

/// One document in the folder. Directories carry no file data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Relative to the folder root, `/`-separated.
    pub path: String,
    pub size: u64,
    pub mtime_ms: i64,
    pub is_directory: bool,
}

/// The emulator's folder (SAF in Kotlin, Task 9). Every returned path is untrusted.
pub trait TreeFs: Send + Sync {
    /// Files and directories under `rel`, recursive. A missing `rel` is `Ok(vec![])`.
    ///
    /// # Errors
    /// Any I/O error from the provider.
    fn list(&self, rel: &str) -> io::Result<Vec<Entry>>;
    /// # Errors
    /// Any I/O error from the provider.
    fn read(&self, rel: &str) -> io::Result<Vec<u8>>;
    /// Creates parents. `AlreadyExists` if `rel` exists (a provider that renames on create must
    /// report it as such).
    ///
    /// # Errors
    /// `AlreadyExists` or any I/O error.
    fn write_new(&self, rel: &str, bytes: &[u8]) -> io::Result<()>;
    /// Deletes `target` if present, then renames `tmp` to `target`'s name.
    ///
    /// # Errors
    /// Any I/O error.
    fn replace(&self, tmp: &str, target: &str) -> io::Result<()>;
    /// Idempotent. Used only for temp files.
    ///
    /// # Errors
    /// Any I/O error other than not-found.
    fn delete(&self, rel: &str) -> io::Result<()>;
}

/// A path from the folder is safe if every component is a plain name.
pub fn is_safe(path: &str) -> bool {
    !path.is_empty()
        && path.split('/').all(|c| {
            !c.is_empty()
                && c != "."
                && c != ".."
                && !c.contains('\\')
                && !c.chars().any(char::is_control)
        })
}

pub fn in_scope(path: &str, scope: &[String]) -> bool {
    scope.iter().any(|s| {
        path == s
            || path
                .strip_prefix(s.as_str())
                .is_some_and(|r| r.starts_with('/'))
    })
}

#[allow(clippy::case_sensitive_file_extension_comparisons)] // fixed suffix, same as the engine
pub fn is_temp(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.starts_with(".lemusync-") && name.ends_with(".tmp")
}
