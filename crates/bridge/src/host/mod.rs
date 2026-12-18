//! The Android engine host and the adapters from the foreign traits (`native`) to the engine's
//! `SecretStore` and the host's `TreeFs`. Plain Rust, so it runs in Linux tests.

pub(crate) mod error;
mod hooks;
mod secrets;
mod start;
mod tree;

pub use error::{FoldersReport, HostError};
pub(crate) use secrets::SecretsAdapter;
pub(crate) use start::{add_tree_global, hosted, start_global};
pub(crate) use tree::TreeAdapter;
