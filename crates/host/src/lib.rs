//! The engine host: what runs around a `ServiceHandle` regardless of the shell (the daemon,
//! or the app's own process on Android). Architecture §Layers.
#![forbid(unsafe_code)]

mod mirror;
mod serve;

pub use mirror::{Entry, FakeTree, Mirror, Report, TreeFs};
pub use serve::{
    AnswerFuture, BeforeFuture, HookFuture, Hooks, NoHooks, Ticket, serve, touches_saves,
};
