//! `ForeignSecrets` as the engine's `SecretStore`.

use std::fmt;
use std::sync::Arc;

use lemusync_engine::{EngineError, SecretStore};
use zeroize::Zeroizing;

use crate::native::{ForeignError, ForeignSecrets};

pub struct SecretsAdapter(Arc<dyn ForeignSecrets>);

impl SecretsAdapter {
    pub fn new(inner: Arc<dyn ForeignSecrets>) -> Self {
        Self(inner)
    }
}

// Hand-written so nothing the foreign side holds can reach a log.
impl fmt::Debug for SecretsAdapter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretsAdapter")
    }
}

/// Fixed codes by variant only; Kotlin text is never forwarded.
fn failed(e: &ForeignError) -> EngineError {
    let code = match e {
        ForeignError::NotFound => "not_found",
        ForeignError::AlreadyExists => "exists",
        ForeignError::Failed { .. } => "keystore",
        ForeignError::Unexpected => "keystore_unexpected",
    };
    EngineError::Secrets(code.to_owned())
}

impl SecretStore for SecretsAdapter {
    fn get(&self, name: &str) -> Result<Option<Zeroizing<String>>, EngineError> {
        self.0
            .get(name.to_owned())
            .map(|v| v.map(Zeroizing::new))
            .map_err(|e| failed(&e))
    }

    fn set(&self, name: &str, value: &str) -> Result<(), EngineError> {
        self.0
            .set(name.to_owned(), value.to_owned())
            .map_err(|e| failed(&e))
    }

    fn delete(&self, name: &str) -> Result<(), EngineError> {
        self.0.delete(name.to_owned()).map_err(|e| failed(&e))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::sync::Mutex;

    use super::*;

    #[derive(Default)]
    struct Mem {
        map: Mutex<BTreeMap<String, String>>,
        fail: bool,
    }

    impl ForeignSecrets for Mem {
        fn get(&self, name: String) -> Result<Option<String>, ForeignError> {
            if self.fail {
                return Err(ForeignError::Failed {
                    detail: "hunter2".into(),
                });
            }
            Ok(self.map.lock().unwrap().get(&name).cloned())
        }
        fn set(&self, name: String, value: String) -> Result<(), ForeignError> {
            self.map.lock().unwrap().insert(name, value);
            Ok(())
        }
        fn delete(&self, name: String) -> Result<(), ForeignError> {
            self.map.lock().unwrap().remove(&name);
            Ok(())
        }
    }

    #[test]
    fn round_trip_and_delete() {
        let s = SecretsAdapter::new(Arc::new(Mem::default()));
        assert!(s.get("k").unwrap().is_none());
        s.set("k", "hunter2").unwrap();
        assert_eq!(s.get("k").unwrap().unwrap().as_str(), "hunter2");
        s.delete("k").unwrap();
        s.delete("k").unwrap();
        assert!(s.get("k").unwrap().is_none());
    }

    #[test]
    fn get_error_is_never_none() {
        let s = SecretsAdapter::new(Arc::new(Mem {
            fail: true,
            ..Mem::default()
        }));
        assert!(matches!(s.get("k"), Err(EngineError::Secrets(_))));
    }

    #[test]
    fn no_secret_in_debug_output() {
        let s = SecretsAdapter::new(Arc::new(Mem::default()));
        s.set("k", "hunter2").unwrap();
        let got = s.get("k").unwrap();
        assert!(!format!("{s:?}").contains("hunter2"));
        assert!(!format!("{got:?}").contains("hunter2"));
        let err = SecretsAdapter::new(Arc::new(Mem {
            fail: true,
            ..Mem::default()
        }))
        .get("k")
        .unwrap_err();
        assert!(!format!("{err:?}").contains("hunter2"));
        assert!(!err.to_string().contains("hunter2"));
        let f = ForeignError::Failed {
            detail: "hunter2".into(),
        };
        assert!(!f.to_string().contains("hunter2"));
        assert!(!format!("{f:?}").contains("hunter2"));
    }

    #[test]
    fn codes_are_fixed_by_variant() {
        let code = |e: ForeignError| failed(&e).to_string();
        assert!(code(ForeignError::NotFound).contains("not_found"));
        assert!(code(ForeignError::AlreadyExists).contains("exists"));
        assert!(code(ForeignError::Failed { detail: "x".into() }).contains("keystore"));
        assert!(code(ForeignError::Unexpected).contains("keystore_unexpected"));
    }
}
