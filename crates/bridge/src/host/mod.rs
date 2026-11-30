//! Adapters from the foreign traits (`native`) to the engine's `SecretStore` and the host's
//! `TreeFs`. Plain Rust, so they run in Linux tests.

#![allow(unused_imports)] // wired by the engine host (Task 8)

mod secrets;
mod tree;

pub use secrets::SecretsAdapter;
pub use tree::TreeAdapter;
