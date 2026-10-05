//! Typed handles for the rigid and static bodies of a world.

use voxel_slot::tagged::Handle;

/// Marker type that distinguishes rigid body handles from other handles.
#[derive(Debug)]
pub enum RigidTag {}

/// Marker type that distinguishes static body handles from other handles.
#[derive(Debug)]
pub enum StaticTag {}

/// Generational handle of a rigid body in a world.
pub type RigidHandle = Handle<RigidTag>;

/// Generational handle of a static body in a world.
pub type StaticHandle = Handle<StaticTag>;
