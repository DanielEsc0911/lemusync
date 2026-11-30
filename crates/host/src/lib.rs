//! The engine host: what runs around a `ServiceHandle` regardless of the shell (the daemon,
//! or the app's own process on Android). Architecture §Layers.
#![forbid(unsafe_code)]

mod serve;

pub use serve::{HookFuture, Hooks, NoHooks, serve, touches_saves};
