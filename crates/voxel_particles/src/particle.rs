//! The plain data of the simulation: particles, spawn requests, movers,
//! contacts and the collision interface.

use voxel_document::{Color, ParticleColor};
use voxel_math::{Transform, Vec3};

/// The longest simulation step; larger deltas are subdivided.
pub const MAX_STEP_SECONDS: f32 = 1.0 / 60.0;
/// The step length used when preprocessing an effect.
pub const PREPROCESS_STEP_SECONDS: f32 = 1.0 / 30.0;

/// The state of one simulated particle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Particle {
    /// World position, or emitter local position for a local effect.
    pub position: Vec3,
    /// Velocity in the same space as the position.
    pub velocity: Vec3,
    /// The point orbit and radial motion are measured from.
    pub origin: Vec3,
    /// The axis orbit and tangential motion turn around.
    pub axis: Vec3,
    /// Colour and opacity after the ramps and the tint.
    pub color: ParticleColor,
    /// The tint multiplied into the colour.
    pub tint: Color,
    /// Rotation in radians.
    pub angle: f32,
    /// Accumulated spin in radians.
    pub spin: f32,
    /// Size in metres.
    pub size: f32,
    /// Seconds lived.
    pub age: f32,
    /// Seconds to live.
    pub lifetime: f32,
    /// Seconds towards the next constant sub emission.
    pub sub_timer: f32,
    /// The seed of the particle's random values.
    pub seed: u32,
    /// Whether the particle is alive.
    pub active: bool,
}

impl Default for Particle {
    /// An inactive particle with the C++ defaults.
    fn default() -> Self {
        Self {
            position: Vec3::ZERO,
            velocity: Vec3::ZERO,
            origin: Vec3::ZERO,
            axis: Vec3::new(0.0, 1.0, 0.0),
            color: ParticleColor {
                color: Color::default(),
                alpha: 1.0,
            },
            tint: Color::default(),
            angle: 0.0,
            spin: 0.0,
            size: 0.0,
            age: 0.0,
            lifetime: 0.0,
            sub_timer: 0.0,
            seed: 0,
            active: false,
        }
    }
}

/// A particle emitted manually with explicit state.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ParticleSpawn {
    /// World position.
    pub position: Vec3,
    /// Velocity added to the effect's own.
    pub velocity: Vec3,
    /// The tint of the particle.
    pub tint: Color,
}

/// A moving box that stirs gas.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ParticleMover {
    /// Pose of the box.
    pub transform: Transform,
    /// Half the size of the box along each of its axes.
    pub half_extents: Vec3,
    /// Linear velocity.
    pub velocity: Vec3,
    /// Angular velocity.
    pub angular_velocity: Vec3,
}

/// A collision point and surface normal.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ParticleContact {
    /// Where the path meets the surface.
    pub position: Vec3,
    /// The unit surface normal.
    pub normal: Vec3,
}

/// The interface the simulation uses to sweep particles against the scene.
pub trait ParticleCollider {
    /// Sweeps a point through the scene from `from` to `to` and returns the
    /// first contact, or nothing if the path is clear.
    fn sweep(&self, from: Vec3, to: Vec3) -> Option<ParticleContact>;
}

/// The counters of the most recent advance.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ParticleStats {
    /// Emitters in the world.
    pub emitters: u32,
    /// Emitters that are enabled, not suspended and active.
    pub simulating: u32,
    /// Live particles, sub particles included.
    pub alive: u32,
    /// Collisions that were hard enough to count.
    pub collisions: u32,
}
