//! What the folder's files looked like when we last saw them.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io;
use std::path::Path;

use lemusync_engine::fsx;
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

const VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    pub size: u64,
    pub mtime_ms: i64,
    pub sha256: String,
}

#[derive(Serialize, Deserialize)]
pub struct Baseline {
    version: u32,
    pub files: BTreeMap<String, Record>,
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .fold(String::with_capacity(64), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        })
}

impl Baseline {
    pub fn empty() -> Self {
        Self {
            version: VERSION,
            files: BTreeMap::new(),
        }
    }

    /// `None` when there is no baseline file (first run or a lost baseline).
    ///
    /// # Errors
    /// A file that exists but cannot be read or understood.
    pub fn load(path: &Path) -> io::Result<Option<Self>> {
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let b: Self = serde_json::from_slice(&bytes)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        if b.version != VERSION {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "unknown baseline version",
            ));
        }
        Ok(Some(b))
    }

    /// # Errors
    /// Any I/O error; the old file is then intact.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let bytes = serde_json::to_vec_pretty(self).map_err(io::Error::other)?;
        fsx::write_atomic(path, &bytes)
    }
}
