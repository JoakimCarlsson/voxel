//! The entity hierarchy of a scene: handles, names, local transforms, parents
//! and children, groups, activity, the destroy queue and the cache of global
//! transforms with its dirty roots.
//!
//! Components stay with their owners. Whatever this crate decides that a
//! component owner must act on, an activity change or a resolved transform, it
//! reports as an ordered list the caller applies, so that the order in which
//! the C++ scene acted is the order it still acts in.

mod error;
mod group;
mod transform;
mod world;

pub use error::{Error, Kind};
pub use transform::{Resolved, Stats};
pub use voxel_slot::Handle;
pub use world::{Config, Effect, Entity, World};
