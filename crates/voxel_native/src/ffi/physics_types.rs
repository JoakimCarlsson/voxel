//! The `repr(C)` structs of the physics world calls, and their conversions to
//! and from the Rust types. Every struct mirrors one in
//! `engine/physics/physics_bridge.hpp`.
//!
//! The math types of `voxel_math` are `repr(C)` structs of floats with the
//! layout of the C++ `Vec3`, `Quat`, `Basis` and `Transform`, so they appear in
//! these structs directly. Flags are `u32`, never `bool`.

use voxel_math::{Transform, Vec3};
use voxel_physics::body::{RigidHandle, StaticHandle};
use voxel_physics::collision::{ray_cast, shape_cast};
use voxel_physics::contact::{Event, Impact, Phase};
use voxel_physics::material::Material;
use voxel_physics::settings::Settings;
use voxel_physics::shape::{Cuboid, Ref};
use voxel_physics::world::Stats;

use super::audio_types::HandleC;

/// Reads a rigid body handle from its C layout.
pub fn rigid_handle(value: HandleC) -> RigidHandle {
    RigidHandle::new(value.index, value.generation)
}

/// Reads a static body handle from its C layout.
pub fn static_handle(value: HandleC) -> StaticHandle {
    StaticHandle::new(value.index, value.generation)
}

/// Writes a rigid body handle to its C layout.
pub fn rigid_handle_c(value: RigidHandle) -> HandleC {
    HandleC {
        index: value.index,
        generation: value.generation,
    }
}

/// Writes a static body handle to its C layout.
pub fn static_handle_c(value: StaticHandle) -> HandleC {
    HandleC {
        index: value.index,
        generation: value.generation,
    }
}

/// Mirrors `VoxelPhysicsMaterial`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct MaterialC {
    /// Density in kilograms per cubic metre.
    pub density: f32,
    /// Coulomb friction coefficient.
    pub friction: f32,
    /// Bounciness between zero and one.
    pub restitution: f32,
    /// Resistance to rolling.
    pub rolling_resistance: f32,
}

impl From<MaterialC> for Material {
    /// Reads a material from its C layout.
    fn from(value: MaterialC) -> Self {
        Self {
            density: value.density,
            friction: value.friction,
            restitution: value.restitution,
            rolling_resistance: value.rolling_resistance,
        }
    }
}

impl From<Material> for MaterialC {
    /// Writes a material to its C layout.
    fn from(value: Material) -> Self {
        Self {
            density: value.density,
            friction: value.friction,
            restitution: value.restitution,
            rolling_resistance: value.rolling_resistance,
        }
    }
}

/// Mirrors `VoxelPhysicsBox`: an oriented box shape.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct BoxC {
    /// Half size along each local axis.
    pub half_extents: Vec3,
    /// Pose of the box in body space.
    pub transform: Transform,
    /// Surface and mass properties.
    pub material: MaterialC,
}

impl From<BoxC> for Cuboid {
    /// Reads a box from its C layout.
    fn from(value: BoxC) -> Self {
        Self {
            half_extents: value.half_extents,
            transform: value.transform,
            material: value.material.into(),
        }
    }
}

impl From<Cuboid> for BoxC {
    /// Writes a box to its C layout.
    fn from(value: Cuboid) -> Self {
        Self {
            half_extents: value.half_extents,
            transform: value.transform,
            material: value.material.into(),
        }
    }
}

/// Mirrors `VoxelPhysicsSettings`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SettingsC {
    /// Acceleration of gravity.
    pub gravity: Vec3,
    /// Length of one fixed step in seconds.
    pub fixed_step_seconds: f32,
    /// Substeps per step.
    pub substeps: u32,
    /// Most steps a frame runs.
    pub max_steps_per_frame: u32,
    /// Contact spring frequency.
    pub contact_hertz: f32,
    /// Contact spring damping ratio.
    pub contact_damping_ratio: f32,
    /// Largest speed at which penetration is resolved.
    pub contact_push_out_speed: f32,
    /// Approach speed below which restitution is ignored.
    pub restitution_threshold: f32,
    /// Allowed penetration in metres.
    pub linear_slop: f32,
    /// Linear speed below which a body may sleep.
    pub sleep_velocity_threshold: f32,
    /// Angular speed below which a body may sleep.
    pub sleep_angular_velocity_threshold: f32,
    /// Seconds below the thresholds before an island sleeps.
    pub time_to_sleep: f32,
    /// Nonzero when islands may sleep.
    pub sleeping_enabled: u32,
    /// Nonzero when contacts are reused while bodies barely move.
    pub contact_recycling_enabled: u32,
    /// Nonzero when fast bodies are swept against static shapes.
    pub continuous_enabled: u32,
    /// Worker threads; zero picks automatically.
    pub worker_threads: u32,
    /// Preferred solver lane count; zero picks automatically.
    pub simd_lanes: u32,
}

impl From<SettingsC> for Settings {
    /// Reads settings from their C layout.
    fn from(value: SettingsC) -> Self {
        Self {
            gravity: value.gravity,
            fixed_step_seconds: value.fixed_step_seconds,
            substeps: value.substeps,
            max_steps_per_frame: value.max_steps_per_frame,
            contact_hertz: value.contact_hertz,
            contact_damping_ratio: value.contact_damping_ratio,
            contact_push_out_speed: value.contact_push_out_speed,
            restitution_threshold: value.restitution_threshold,
            linear_slop: value.linear_slop,
            sleep_velocity_threshold: value.sleep_velocity_threshold,
            sleep_angular_velocity_threshold: value.sleep_angular_velocity_threshold,
            time_to_sleep: value.time_to_sleep,
            sleeping_enabled: value.sleeping_enabled != 0,
            contact_recycling_enabled: value.contact_recycling_enabled != 0,
            continuous_enabled: value.continuous_enabled != 0,
            worker_threads: value.worker_threads,
            simd_lanes: value.simd_lanes,
        }
    }
}

impl From<Settings> for SettingsC {
    /// Writes settings to their C layout.
    fn from(value: Settings) -> Self {
        Self {
            gravity: value.gravity,
            fixed_step_seconds: value.fixed_step_seconds,
            substeps: value.substeps,
            max_steps_per_frame: value.max_steps_per_frame,
            contact_hertz: value.contact_hertz,
            contact_damping_ratio: value.contact_damping_ratio,
            contact_push_out_speed: value.contact_push_out_speed,
            restitution_threshold: value.restitution_threshold,
            linear_slop: value.linear_slop,
            sleep_velocity_threshold: value.sleep_velocity_threshold,
            sleep_angular_velocity_threshold: value.sleep_angular_velocity_threshold,
            time_to_sleep: value.time_to_sleep,
            sleeping_enabled: u32::from(value.sleeping_enabled),
            contact_recycling_enabled: u32::from(value.contact_recycling_enabled),
            continuous_enabled: u32::from(value.continuous_enabled),
            worker_threads: value.worker_threads,
            simd_lanes: value.simd_lanes,
        }
    }
}

/// Mirrors `VoxelPhysicsStats`: the counters of the last step.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct StatsC {
    /// Bodies in the awake set.
    pub awake_bodies: u32,
    /// Bodies in sleeping sets.
    pub sleeping_bodies: u32,
    /// Bodies that are not simulated.
    pub inactive_bodies: u32,
    /// Static bodies.
    pub static_bodies: u32,
    /// Pairs the broadphase reported.
    pub broad_phase_pairs: u32,
    /// Contacts that are touching.
    pub touching_contacts: u32,
    /// Contact points in touching contacts.
    pub contact_points: u32,
    /// Awake islands.
    pub islands: u32,
    /// Contacts reused without the narrowphase.
    pub recycled_contacts: u32,
    /// Constraint graph colours in use.
    pub contact_colors: u32,
    /// Solver lanes in use.
    pub solver_lanes: u32,
    /// Contacts that found no colour.
    pub overflow_contacts: u32,
}

impl From<Stats> for StatsC {
    /// Writes the counters to their C layout.
    fn from(value: Stats) -> Self {
        Self {
            awake_bodies: value.awake_bodies,
            sleeping_bodies: value.sleeping_bodies,
            inactive_bodies: value.inactive_bodies,
            static_bodies: value.static_bodies,
            broad_phase_pairs: value.broad_phase_pairs,
            touching_contacts: value.touching_contacts,
            contact_points: value.contact_points,
            islands: value.islands,
            recycled_contacts: value.recycled_contacts,
            contact_colors: value.contact_colors,
            solver_lanes: value.solver_lanes,
            overflow_contacts: value.overflow_contacts,
        }
    }
}

/// Bit of [`StaticStateC::flags`] set while the body takes part in simulation.
pub const STATIC_FLAG_SIMULATED: u32 = 1;

/// Bit of [`StaticStateC::flags`] set while the body is kinematic.
pub const STATIC_FLAG_KINEMATIC: u32 = 1 << 1;

/// Mirrors `VoxelPhysicsStaticState`: what a static body mirror reads in bulk.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct StaticStateC {
    /// Pose.
    pub transform: Transform,
    /// Orientation the basis of the pose is derived from.
    pub rotation: voxel_math::Quat,
    /// Linear velocity derived from the last step.
    pub linear_velocity: Vec3,
    /// Angular velocity derived from the last step.
    pub angular_velocity: Vec3,
    /// The `STATIC_FLAG_*` bits.
    pub flags: u32,
}

/// Mirrors `VoxelPhysicsRayQuery`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct RayQueryC {
    /// Start of the ray.
    pub origin: Vec3,
    /// Vector from the start to the end of the ray.
    pub translation: Vec3,
}

impl From<RayQueryC> for ray_cast::Query {
    /// Reads a ray query from its C layout.
    fn from(value: RayQueryC) -> Self {
        Self {
            origin: value.origin,
            translation: value.translation,
        }
    }
}

/// Mirrors `VoxelPhysicsRayHit`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct RayHitC {
    /// Rigid body that was hit; invalid for a static body.
    pub rigid_body: HandleC,
    /// Static body that was hit; invalid for a rigid body.
    pub static_body: HandleC,
    /// Index of the shape that was hit.
    pub shape: u32,
    /// World position of the hit.
    pub position: Vec3,
    /// World normal of the face that was hit.
    pub normal: Vec3,
    /// Fraction of the query translation at which the ray hit.
    pub fraction: f32,
}

impl From<ray_cast::Hit> for RayHitC {
    /// Writes a ray hit to its C layout.
    fn from(value: ray_cast::Hit) -> Self {
        Self {
            rigid_body: rigid_handle_c(value.rigid_body),
            static_body: static_handle_c(value.static_body),
            shape: value.shape,
            position: value.position,
            normal: value.normal,
            fraction: value.fraction,
        }
    }
}

/// Mirrors `VoxelPhysicsShapeCastQuery`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ShapeCastQueryC {
    /// Half size of the box along each local axis.
    pub half_extents: Vec3,
    /// Start pose of the box.
    pub from: Transform,
    /// Vector the box is swept along.
    pub translation: Vec3,
    /// Largest fraction of the translation to test.
    pub max_fraction: f32,
    /// Rigid body whose shapes are ignored.
    pub exclude_rigid_body: HandleC,
    /// Static body whose shapes are ignored.
    pub exclude_static_body: HandleC,
}

impl From<ShapeCastQueryC> for shape_cast::Query {
    /// Reads a shape cast query from its C layout.
    fn from(value: ShapeCastQueryC) -> Self {
        Self {
            half_extents: value.half_extents,
            from: value.from,
            translation: value.translation,
            max_fraction: value.max_fraction,
            exclude_rigid_body: rigid_handle(value.exclude_rigid_body),
            exclude_static_body: static_handle(value.exclude_static_body),
        }
    }
}

/// Mirrors `VoxelPhysicsShapeCastHit`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ShapeCastHitC {
    /// Rigid body that was hit; invalid for a static body.
    pub rigid_body: HandleC,
    /// Static body that was hit; invalid for a rigid body.
    pub static_body: HandleC,
    /// Index of the shape that was hit.
    pub shape: u32,
    /// World position of the contact.
    pub position: Vec3,
    /// World normal of the contact.
    pub normal: Vec3,
    /// Fraction of the translation at the contact.
    pub fraction: f32,
    /// Nonzero when the box already overlapped the shape at the start.
    pub initial_overlap: u32,
}

impl From<shape_cast::Hit> for ShapeCastHitC {
    /// Writes a shape cast hit to its C layout.
    fn from(value: shape_cast::Hit) -> Self {
        Self {
            rigid_body: rigid_handle_c(value.rigid_body),
            static_body: static_handle_c(value.static_body),
            shape: value.shape,
            position: value.position,
            normal: value.normal,
            fraction: value.fraction,
            initial_overlap: u32::from(value.initial_overlap),
        }
    }
}

/// Mirrors `VoxelPhysicsOverlapQuery`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct OverlapQueryC {
    /// Half size of the box along each local axis.
    pub half_extents: Vec3,
    /// Pose of the box.
    pub at: Transform,
    /// Rigid body whose shapes are ignored.
    pub exclude_rigid_body: HandleC,
    /// Static body whose shapes are ignored.
    pub exclude_static_body: HandleC,
}

impl From<OverlapQueryC> for shape_cast::OverlapQuery {
    /// Reads an overlap query from its C layout.
    fn from(value: OverlapQueryC) -> Self {
        Self {
            half_extents: value.half_extents,
            at: value.at,
            exclude_rigid_body: rigid_handle(value.exclude_rigid_body),
            exclude_static_body: static_handle(value.exclude_static_body),
        }
    }
}

/// Mirrors `VoxelPhysicsOverlapContact`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct OverlapContactC {
    /// Rigid body that overlaps; invalid for a static body.
    pub rigid_body: HandleC,
    /// Static body that overlaps; invalid for a rigid body.
    pub static_body: HandleC,
    /// Index of the overlapping shape.
    pub shape: u32,
    /// World position of the deepest contact point.
    pub position: Vec3,
    /// World normal of the contact.
    pub normal: Vec3,
    /// Penetration depth.
    pub depth: f32,
}

impl From<shape_cast::OverlapContact> for OverlapContactC {
    /// Writes an overlap contact to its C layout.
    fn from(value: shape_cast::OverlapContact) -> Self {
        Self {
            rigid_body: rigid_handle_c(value.rigid_body),
            static_body: static_handle_c(value.static_body),
            shape: value.shape,
            position: value.position,
            normal: value.normal,
            depth: value.depth,
        }
    }
}

/// Mirrors `VoxelPhysicsContactEvent`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct EventC {
    /// 0 began, 1 persisted, 2 ended.
    pub phase: u32,
    /// First rigid body, when the first shape is rigid.
    pub rigid_a: HandleC,
    /// First static body, when the first shape is static.
    pub static_a: HandleC,
    /// Second rigid body, when the second shape is rigid.
    pub rigid_b: HandleC,
    /// Second static body, when the second shape is static.
    pub static_b: HandleC,
    /// World position of the first contact point.
    pub point: Vec3,
    /// World normal from the first shape to the second.
    pub normal: Vec3,
    /// Normal impulse of the first point.
    pub impulse: f32,
    /// Closing speed along the normal.
    pub closing_speed: f32,
}

impl From<Event> for EventC {
    /// Writes a contact event to its C layout.
    fn from(value: Event) -> Self {
        Self {
            phase: match value.phase {
                Phase::Began => 0,
                Phase::Persisted => 1,
                Phase::Ended => 2,
            },
            rigid_a: rigid_handle_c(value.rigid_a),
            static_a: static_handle_c(value.static_a),
            rigid_b: rigid_handle_c(value.rigid_b),
            static_b: static_handle_c(value.static_b),
            point: value.point,
            normal: value.normal,
            impulse: value.impulse,
            closing_speed: value.closing_speed,
        }
    }
}

/// Mirrors `VoxelPhysicsShapeRef`: one shape of a rigid or a static body.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ShapeRefC {
    /// Rigid body that owns the shape, when it is not static.
    pub rigid: HandleC,
    /// Static body that owns the shape, when it is static.
    pub fixed: HandleC,
    /// Index of the shape in its body.
    pub shape: u32,
}

impl From<Ref> for ShapeRefC {
    /// Writes a shape reference to its C layout.
    fn from(value: Ref) -> Self {
        Self {
            rigid: rigid_handle_c(value.rigid),
            fixed: static_handle_c(value.fixed),
            shape: value.shape,
        }
    }
}

/// Mirrors `VoxelPhysicsImpact`: one touching manifold point that carried an
/// impulse.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ImpactC {
    /// First shape of the contact.
    pub shape_a: ShapeRefC,
    /// Second shape of the contact.
    pub shape_b: ShapeRefC,
    /// World position of the manifold point.
    pub point: Vec3,
    /// Contact normal from the first shape to the second.
    pub normal: Vec3,
    /// Approach speed along the normal.
    pub closing_speed: f32,
    /// Largest normal impulse the point carried.
    pub impulse: f32,
}

impl From<Impact> for ImpactC {
    /// Writes an impact sample to its C layout.
    fn from(value: Impact) -> Self {
        Self {
            shape_a: value.shape_a.into(),
            shape_b: value.shape_b.into(),
            point: value.point,
            normal: value.normal,
            closing_speed: value.closing_speed,
            impulse: value.impulse,
        }
    }
}

/// The sizes the C++ side asserts.
const _: () = {
    assert!(size_of::<MaterialC>() == 16);
    assert!(size_of::<BoxC>() == 76);
    assert!(size_of::<SettingsC>() == 76);
    assert!(size_of::<StatsC>() == 48);
    assert!(size_of::<StaticStateC>() == 92);
    assert!(size_of::<RayQueryC>() == 24);
    assert!(size_of::<RayHitC>() == 48);
    assert!(size_of::<ShapeCastQueryC>() == 92);
    assert!(size_of::<ShapeCastHitC>() == 52);
    assert!(size_of::<OverlapQueryC>() == 76);
    assert!(size_of::<OverlapContactC>() == 48);
    assert!(size_of::<EventC>() == 68);
    assert!(size_of::<ShapeRefC>() == 20);
    assert!(size_of::<ImpactC>() == 72);
    assert!(size_of::<voxel_physics::body::RigidState>() == 228);
};
