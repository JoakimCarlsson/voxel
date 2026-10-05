//! The entity hierarchy of a scene: handles, names, local transforms, parents
//! and children, groups, activity, the destroy queue and the cache of global
//! transforms with its dirty roots.
//!
//! Components stay with their owners. Whatever this crate decides that a
//! component owner must act on, an activity change or a resolved transform, it
//! reports as an ordered list the caller applies, so that the order in which
//! the C++ scene acted is the order it still acts in.
//!
//! The [`Runtime`] holds the bookkeeping of the behaviours a scene runs: their
//! order, activity, subscriptions and spawn requests.

mod error;
mod group;
mod runtime;
mod transform;
mod world;

pub use error::{Error, Kind};
pub use runtime::{Channel, Entry, Outcome, Runtime, SlotId, SpawnState, SpawnToken};
pub use transform::{Resolved, Stats};
pub use voxel_slot::Handle;
pub use world::{Config, Effect, Entity, World};
