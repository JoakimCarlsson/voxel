//! The particle simulation: emitters, effects, fields and collision queries,
//! headless and deterministic.
//!
//! The authored effect is [`voxel_document::ParticleEffect`]; this crate adds
//! its sampling ([`effect`]), the stateless weather fields ([`field`]) and the
//! simulation of emitters in a [`ParticleWorld`]. Collision is supplied through
//! the [`ParticleCollider`] trait, so the crate knows nothing of voxel grids or
//! windows.

pub mod effect;
mod emitter;
pub mod field;
mod gas;
mod particle;
mod random;
mod sim;
mod world;

pub use effect::{
    FIELD_MAX_COUNT, FIELD_RAMP_SAMPLES, IMPACT_MAX_COUNT, IMPACT_SAMPLES, MAX_AMOUNT, ParameterId,
    default_particle_color, field_count, field_volume, impact_count, parameter, parameter_mut,
    sample_curve, sample_gradient, sort_curve, sort_gradient,
};
pub use emitter::{Emitter, EmitterHandle, EmitterTag};
pub use particle::{
    MAX_STEP_SECONDS, PREPROCESS_STEP_SECONDS, Particle, ParticleCollider, ParticleContact,
    ParticleMover, ParticleSpawn, ParticleStats,
};
pub use world::{EffectHandle, EffectTag, ParticleWorld};
