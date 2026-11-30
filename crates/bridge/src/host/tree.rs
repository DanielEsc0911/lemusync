//! `ForeignTree` as the host's `TreeFs`.

use std::io;
use std::sync::Arc;

use lemusync_host::{Entry, TreeFs};

use crate::native::{ForeignError, ForeignTree};

pub struct TreeAdapter(Arc<dyn ForeignTree>);

impl TreeAdapter {
    pub fn new(inner: Arc<dyn ForeignTree>) -> Self {
        Self(inner)
    }
}

fn io_err(e: &ForeignError) -> io::Error {
    match e {
        ForeignError::AlreadyExists => io::ErrorKind::AlreadyExists.into(),
        ForeignError::NotFound => io::ErrorKind::NotFound.into(),
        ForeignError::Failed { .. } => io::Error::other("failed"),
        ForeignError::Unexpected => io::Error::other("unexpected"),
    }
}

impl TreeFs for TreeAdapter {
    fn list(&self, rel: &str) -> io::Result<Vec<Entry>> {
        match self.0.list(rel.to_owned()) {
            Ok(v) => Ok(v
                .into_iter()
                .map(|e| Entry {
                    path: e.path,
                    size: e.size,
                    mtime_ms: e.mtime_ms,
                    is_directory: e.is_directory,
                })
                .collect()),
            // The contract: a missing `rel` is an empty list.
            Err(ForeignError::NotFound) => Ok(Vec::new()),
            Err(e) => Err(io_err(&e)),
        }
    }

    fn read(&self, rel: &str) -> io::Result<Vec<u8>> {
        self.0.read(rel.to_owned()).map_err(|e| io_err(&e))
    }

    fn write_new(&self, rel: &str, bytes: &[u8]) -> io::Result<()> {
        self.0
            .write_new(rel.to_owned(), bytes.to_vec())
            .map_err(|e| io_err(&e))
    }

    fn replace(&self, tmp: &str, target: &str) -> io::Result<()> {
        self.0
            .replace(tmp.to_owned(), target.to_owned())
            .map_err(|e| io_err(&e))
    }

    fn delete(&self, rel: &str) -> io::Result<()> {
        match self.0.delete(rel.to_owned()) {
            Err(ForeignError::NotFound) => Ok(()),
            r => r.map_err(|e| io_err(&e)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native::ForeignEntry;

    struct Stub(ForeignError);

    impl ForeignTree for Stub {
        fn list(&self, _: String) -> Result<Vec<ForeignEntry>, ForeignError> {
            Err(self.0.clone())
        }
        fn read(&self, rel: String) -> Result<Vec<u8>, ForeignError> {
            if rel == "ok" {
                Ok(vec![0, 255, 7])
            } else {
                Err(self.0.clone())
            }
        }
        fn write_new(&self, _: String, bytes: Vec<u8>) -> Result<(), ForeignError> {
            if bytes == [1, 2, 3] {
                Err(self.0.clone())
            } else {
                Ok(())
            }
        }
        fn replace(&self, _: String, _: String) -> Result<(), ForeignError> {
            Err(self.0.clone())
        }
        fn delete(&self, _: String) -> Result<(), ForeignError> {
            Err(self.0.clone())
        }
    }

    fn adapter(e: ForeignError) -> TreeAdapter {
        TreeAdapter::new(Arc::new(Stub(e)))
    }

    #[test]
    fn maps_kinds() {
        let t = adapter(ForeignError::AlreadyExists);
        assert_eq!(
            t.write_new("a", &[1, 2, 3]).unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        let t = adapter(ForeignError::NotFound);
        assert_eq!(t.read("x").unwrap_err().kind(), io::ErrorKind::NotFound);
        assert_eq!(
            t.replace("a", "b").unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
        let t = adapter(ForeignError::Failed {
            detail: "boom".into(),
        });
        let e = t.read("x").unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::Other);
        assert!(!e.to_string().contains("boom"));
        let e = adapter(ForeignError::Unexpected).read("x").unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::Other);
        assert_eq!(e.to_string(), "unexpected");
    }

    #[test]
    fn bytes_pass_through_and_contract_edges() {
        let t = adapter(ForeignError::NotFound);
        assert_eq!(t.read("ok").unwrap(), vec![0, 255, 7]);
        assert!(t.write_new("a", &[9]).is_ok());
        assert_eq!(t.list("gone").unwrap(), Vec::<Entry>::new());
        assert!(t.delete("gone").is_ok());
        let t = adapter(ForeignError::Failed { detail: "x".into() });
        assert!(t.list("a").is_err());
        assert!(t.delete("a").is_err());
    }
}
