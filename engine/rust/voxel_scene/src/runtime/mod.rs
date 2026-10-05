//! The behaviour runtime's bookkeeping: which behaviours exist and in what
//! order they run, which of them are active, who listens to which events, and
//! the requests to spawn a prefab with their outcomes.
//!
//! The behaviours themselves are objects of the game and stay with the caller,
//! which names each by the [`SlotId`] this module issued. Whatever the runtime
//! decides that the caller must act on, an activation change or a behaviour to
//! tear down, is returned as an ordered answer the caller applies.
//!
//! Modules:
//!
//! - `slots`: the behaviours in execution order and their lifecycle state
//! - `spawn`: spawn requests, tokens and results
//! - `behaviours`: the [`Runtime`] that joins them with the entity world

mod behaviours;
mod driver;
mod slots;
mod spawn;

pub use behaviours::Runtime;
pub use driver::{Access, Call, Counts, Driver, Failure, Host, Spawn, Spawned, Zone};
pub use slots::{Channel, Entry, SlotId};
pub use spawn::{Outcome, SpawnState, SpawnToken};
