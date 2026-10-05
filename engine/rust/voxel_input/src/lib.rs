//! Named input actions and the physical inputs bound to them, and the state of
//! the keyboard and mouse those actions are evaluated against.
//!
//! Keys and buttons are plain codes: this crate knows only how many of each
//! exist, so the caller decides what they mean.

mod map;
mod state;

pub use map::{BindError, Binding, BindingKind, Map};
pub use state::{ActionError, State};
