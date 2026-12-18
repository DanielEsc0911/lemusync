//! The one in-flight write into the emulator folder, so a crash can be finished or rolled back.

use std::io;
use std::path::{Path, PathBuf};

use lemusync_engine::fsx;
use serde::{Deserialize, Serialize};

use super::tree::is_temp;

pub const NAME: &str = "write-journal.json";
const VERSION: u32 = 1;

#[derive(Debug, Serialize, Deserialize)]
pub struct Journal {
    version: u32,
    /// The temp file next to the target, folder-relative.
    pub tmp: String,
    pub target: String,
    /// Hex sha256 of the bytes the temp file must hold when complete.
    pub sha256: String,
}

pub fn path(state_dir: &Path) -> PathBuf {
    state_dir.join(NAME)
}

fn bad(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.to_owned())
}

impl Journal {
    pub fn new(tmp: &str, target: &str, sha256: &str) -> Self {
        Self {
            version: VERSION,
            tmp: tmp.to_owned(),
            target: target.to_owned(),
            sha256: sha256.to_owned(),
        }
    }

    /// Written atomically, before the temp file exists.
    pub fn write(&self, state_dir: &Path) -> io::Result<()> {
        let bytes = serde_json::to_vec(self).map_err(io::Error::other)?;
        fsx::write_atomic(&path(state_dir), &bytes)
    }

    /// `None` when there is no journal.
    pub fn load(state_dir: &Path) -> io::Result<Option<Self>> {
        let bytes = match std::fs::read(path(state_dir)) {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let j: Self = serde_json::from_slice(&bytes).map_err(|e| bad(&e.to_string()))?;
        if j.version != VERSION {
            return Err(bad("unknown journal version"));
        }
        Ok(Some(j))
    }

    /// The journal is data: both paths must be safe and in scope, the temp named like ours and
    /// next to the target.
    pub fn check(&self, safe_in_scope: impl Fn(&str) -> bool) -> io::Result<()> {
        let dir = |p: &str| p.rsplit_once('/').map(|x| x.0.to_owned());
        if safe_in_scope(&self.tmp)
            && safe_in_scope(&self.target)
            && is_temp(&self.tmp)
            && !is_temp(&self.target)
            && self.tmp != self.target
            && dir(&self.tmp) == dir(&self.target)
            && self.sha256.len() == 64
            && self.sha256.bytes().all(|b| b.is_ascii_hexdigit())
        {
            Ok(())
        } else {
            Err(bad("journal names paths outside the scope"))
        }
    }

    pub fn remove(state_dir: &Path) -> io::Result<()> {
        match std::fs::remove_file(path(state_dir)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}
