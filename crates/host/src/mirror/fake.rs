//! An in-memory folder for tests and for hosts without SAF.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::sync::{Mutex, PoisonError};

use super::tree::{Entry, TreeFs};

#[derive(Default)]
pub struct FakeTree {
    dirs: Mutex<BTreeSet<String>>,
    files: Mutex<BTreeMap<String, (Vec<u8>, i64)>>,
}

impl FakeTree {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Includes an existing directory even when no files are in it.
    pub fn put_dir(&self, path: &str) {
        self.dirs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(path.to_owned());
    }

    /// Puts a file with an explicit mtime, replacing any. Accepts hostile names on purpose.
    ///
    pub fn put(&self, path: &str, bytes: &[u8], mtime_ms: i64) {
        self.files
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(path.to_owned(), (bytes.to_vec(), mtime_ms));
    }

    #[must_use]
    pub fn get(&self, path: &str) -> Option<Vec<u8>> {
        self.files
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(path)
            .map(|f| f.0.clone())
    }

    pub fn remove(&self, path: &str) {
        self.files
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(path);
    }

    #[must_use]
    pub fn paths(&self) -> Vec<String> {
        self.files
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .keys()
            .cloned()
            .collect()
    }
}

fn under(path: &str, rel: &str) -> bool {
    rel.is_empty() || path == rel || path.strip_prefix(rel).is_some_and(|r| r.starts_with('/'))
}

impl TreeFs for FakeTree {
    fn list(&self, rel: &str) -> io::Result<Vec<Entry>> {
        let files = self.files.lock().unwrap_or_else(PoisonError::into_inner);
        let dirs = self.dirs.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(files
            .iter()
            .filter(|(p, _)| under(p, rel))
            .map(|(p, (b, m))| Entry {
                path: p.clone(),
                size: b.len() as u64,
                mtime_ms: *m,
                is_directory: false,
            })
            .chain(dirs.iter().filter(|p| under(p, rel)).map(|p| Entry {
                path: p.clone(),
                size: 0,
                mtime_ms: 0,
                is_directory: true,
            }))
            .collect())
    }

    fn read(&self, rel: &str) -> io::Result<Vec<u8>> {
        self.get(rel)
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
    }

    fn write_new(&self, rel: &str, bytes: &[u8]) -> io::Result<()> {
        let mut files = self.files.lock().unwrap_or_else(PoisonError::into_inner);
        if files.contains_key(rel) {
            return Err(io::Error::from(io::ErrorKind::AlreadyExists));
        }
        files.insert(rel.to_owned(), (bytes.to_vec(), 1));
        Ok(())
    }

    fn replace(&self, tmp: &str, target: &str) -> io::Result<()> {
        let mut files = self.files.lock().unwrap_or_else(PoisonError::into_inner);
        let moved = files
            .remove(tmp)
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
        files.insert(target.to_owned(), moved);
        Ok(())
    }

    fn delete(&self, rel: &str) -> io::Result<()> {
        self.files
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(rel);
        Ok(())
    }
}
