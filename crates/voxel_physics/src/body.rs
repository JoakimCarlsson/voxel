//! Bodies and what they are made of: rigid and static bodies, their handles,
//! mass properties, the change log and the access bridge the world uses on
//! private body state.
//!
//! Shapes and materials live in the sibling [`shape`](crate::shape) and
//! [`material`](crate::material) modules. Items are named for their role in
//! this module, so [`Rigid`] and [`Static`] are the two body kinds,
//! [`RigidHandle`] and [`StaticHandle`] name them in a world, and [`Error`]
//! reports a rejected body operation; it is used as `body::Error`.
//! [`mass_properties::compute`] is reached through its module for the same
//! reason.

mod bridge;
mod change_log;
mod error;
mod identity;
pub mod mass_properties;
mod rigid;
mod state;
mod statics;

pub use bridge::WorldAccess;
pub use change_log::ChangeLog;
pub use error::Error;
pub use identity::{RigidHandle, RigidTag, StaticHandle, StaticTag};
pub use mass_properties::{MassProperties, box_inertia, box_volume, steiner};
pub use rigid::Rigid;
pub use state::{
    FLAG_BULLET, FLAG_CAN_SLEEP, FLAG_COLLIDABLE, FLAG_DEBRIS, FLAG_SIMULATED, FLAG_SLEEPING,
    RigidState,
};
pub use statics::Static;
