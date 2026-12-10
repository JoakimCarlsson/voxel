//! The entity hierarchy of a scene: handles, names, local transforms, parents
//! and children, groups, activity, the destroy queue and the cache of global
//! transforms with its dirty roots.
//!
//! Components stay with their owners. Whatever this crate decides that a
//! component owner must act on, an activity change or a resolved transform, it
//! reports as an ordered list the caller applies, so that the order in which
//! the scene acted is the order it still acts in.
//!
//! The [`Runtime`] holds the bookkeeping of the behaviours a scene runs: their
//! order, activity, subscriptions and spawn requests, and the [`Driver`] decides
//! when the host's behaviours are created, enabled, updated, told of events and
//! torn down.
//!
//! The [`Bodies`] table holds the state of the voxel bodies and takes the
//! physics step with its destruction pass, [`realize_document`] walks an
//! authored document into the scene, and [`assemble`] decides what a render
//! frame holds. Each asks a host, which owns the objects, to perform every step
//! that touches one.

mod bodies;
mod camera;
mod components;
mod error;
mod frame;
mod group;
mod realize;
mod runtime;
mod transform;
mod view;
mod world;

pub use bodies::Host as BodiesHost;
pub use bodies::{
    Analysis, Blow, Bodies, Body, Break, Carve, Collider, ColliderMaterial, Component, Crush,
    FailedCell, GridView, Group, Hole, Impact, ImpactParams, Kind as BodyKind, Motion,
    Outcome as DestructionOutcome, Piece, Pose, Replaced, Settings, Settling, ShapeRef, Split,
    Stats as DestructionStats, Summary, build_changed_colliders, build_colliders,
};
pub use camera::{CameraSource, clamp_clip, clamp_fov, clamp_size, looking_at};
pub use components::{Change, ComponentRef, Components, KINDS, Kind as ComponentKind};
pub use error::{Error, Kind};
pub use frame::{
    Assembled, Curve, CurvePoint, EffectLight, EffectSource, EmitterSource, Gradient, GradientStop,
    Inputs, LightSource, Rgba, Simulated, Sky, SkyMode, SubEmitter, assemble, field_count,
    impact_count,
};
pub use realize::{
    Abort, Built, Class, ComponentInfo, Config as RealizeConfig, EntityConfig, EntityInfo, Guid,
    Host as RealizeHost, InstanceInfo, realize_document, realize_scene,
};
pub use runtime::{
    Access, Call, Channel, Counts, Driver, Entry, Failure, Host, Outcome, Runtime, SlotId, Spawn,
    SpawnState, SpawnToken, Spawned, Zone,
};
pub use transform::{Resolved, Stats};
pub use view::{Limit, clamp_light, light_facing, volume_dims, volume_size};
pub use voxel_slot::Handle;
pub use world::{Config, Effect, Entity, World};
