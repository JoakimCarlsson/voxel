//! One running instance of a particle effect.

use voxel_document::Color;
use voxel_math::{Aabb, Transform, Vec3};
use voxel_slot::tagged::Handle;

use crate::EffectHandle;
use crate::field::FieldState;
use crate::particle::{Particle, ParticleSpawn};

/// The kind marker of emitter handles.
#[derive(Clone, Copy, Debug)]
pub struct EmitterTag;

/// A handle to an emitter of a [`ParticleWorld`](crate::ParticleWorld).
pub type EmitterHandle = Handle<EmitterTag>;

/// The most particles an emitter queues for manual emission.
const MAX_PENDING_SPAWNS: usize = crate::effect::MAX_AMOUNT as usize;

/// One running instance of a particle effect.
#[derive(Debug)]
pub struct Emitter {
    /// The main particle storage, including inactive slots.
    pub(crate) particles: Vec<Particle>,
    /// The sub emitter particle storage, including inactive slots.
    pub(crate) sub_particles: Vec<Particle>,
    /// Particles queued by [`emit`](Self::emit).
    pub(crate) pending_spawns: Vec<ParticleSpawn>,
    /// The world transform.
    pub(crate) transform: Transform,
    /// The transform at the end of the previous step.
    pub(crate) previous_transform: Transform,
    /// The velocity derived from the motion.
    pub(crate) velocity: Vec3,
    /// The tint multiplied into every particle.
    pub(crate) tint: Color,
    /// The carried motion of a field.
    pub(crate) field_state: FieldState,
    /// The assigned effect.
    pub(crate) effect: EffectHandle,
    /// The version of the effect the storage was sized for.
    pub(crate) effect_version: u64,
    /// The version of the sub effect the storage was sized for.
    pub(crate) sub_version: u64,
    /// The emission cycle since the restart.
    pub(crate) cycle: u64,
    /// The seed requested for the next restart; zero picks one.
    pub(crate) seed: u32,
    /// The seed in use since the last restart.
    pub(crate) current_seed: u32,
    /// How many times the emitter restarted.
    pub(crate) restarts: u32,
    /// Particles queued by [`burst`](Self::burst).
    pub(crate) burst_pending: u32,
    /// A counter that decorrelates burst and sub particle seeds.
    pub(crate) bursts: u32,
    /// Where the search for a free sub particle starts.
    pub(crate) sub_cursor: u32,
    /// Where the search for a free particle starts.
    pub(crate) emit_cursor: u32,
    /// The number of live particles after the last advance.
    pub(crate) alive: u32,
    /// The position in the emission cycle in `[0, 1)`.
    pub(crate) phase: f32,
    /// Simulated seconds since the last restart.
    pub(crate) elapsed: f32,
    /// Seconds the emitter has been finished and empty.
    pub(crate) idle: f32,
    /// The simulation time multiplier.
    pub(crate) speed_scale: f32,
    /// The fraction of the effect's amount to emit.
    pub(crate) amount_ratio: f32,
    /// Whether the emitter simulates and draws.
    pub(crate) enabled: bool,
    /// Whether simulation is paused.
    pub(crate) suspended: bool,
    /// Whether the emitter spawns.
    pub(crate) emitting: bool,
    /// Whether the next advance restarts the emitter.
    pub(crate) restart_pending: bool,
    /// Whether the transform changed since the last advance.
    pub(crate) moved: bool,
    /// Whether the effect simulates in the emitter's space.
    pub(crate) local: bool,
}

impl Default for Emitter {
    /// An enabled emitter with no effect, waiting to restart.
    fn default() -> Self {
        Self {
            particles: Vec::new(),
            sub_particles: Vec::new(),
            pending_spawns: Vec::new(),
            transform: Transform::IDENTITY,
            previous_transform: Transform::IDENTITY,
            velocity: Vec3::ZERO,
            tint: Color::default(),
            field_state: FieldState::default(),
            effect: EffectHandle::default(),
            effect_version: 0,
            sub_version: 0,
            cycle: 0,
            seed: 0,
            current_seed: 0,
            restarts: 0,
            burst_pending: 0,
            bursts: 0,
            sub_cursor: 0,
            emit_cursor: 0,
            alive: 0,
            phase: 0.0,
            elapsed: 0.0,
            idle: 0.0,
            speed_scale: 1.0,
            amount_ratio: 1.0,
            enabled: true,
            suspended: false,
            emitting: true,
            restart_pending: true,
            moved: false,
            local: false,
        }
    }
}

impl Emitter {
    /// Assigns an effect, clearing particles and scheduling a restart if it
    /// changed.
    pub fn set_effect(&mut self, effect: EffectHandle) {
        if self.effect == effect {
            return;
        }
        self.effect = effect;
        self.effect_version = 0;
        self.particles.clear();
        self.sub_particles.clear();
        self.restart_pending = true;
    }

    /// The assigned effect.
    pub fn effect(&self) -> EffectHandle {
        self.effect
    }

    /// Enables or disables simulation and drawing.
    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    /// Whether the emitter is enabled.
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// Pauses or resumes simulation, keeping particles.
    pub fn set_suspended(&mut self, suspended: bool) {
        self.suspended = suspended;
    }

    /// Whether simulation is paused.
    pub fn suspended(&self) -> bool {
        self.suspended
    }

    /// Starts or stops spawning; resuming with no live particles restarts the
    /// effect.
    pub fn set_emitting(&mut self, emitting: bool) {
        if emitting && !self.emitting && self.alive == 0 {
            self.restart_pending = true;
        }
        self.emitting = emitting;
    }

    /// Whether the emitter is spawning.
    pub fn emitting(&self) -> bool {
        self.emitting
    }

    /// Sets the simulation time multiplier.
    pub fn set_speed_scale(&mut self, scale: f32) {
        self.speed_scale = scale;
    }

    /// The simulation time multiplier.
    pub fn speed_scale(&self) -> f32 {
        self.speed_scale
    }

    /// Sets the fraction of the effect's amount to emit, clamped to `[0, 1]`.
    pub fn set_amount_ratio(&mut self, ratio: f32) {
        self.amount_ratio = voxel_math::clamp(ratio, 0.0, 1.0);
    }

    /// The amount fraction.
    pub fn amount_ratio(&self) -> f32 {
        self.amount_ratio
    }

    /// Sets the colour multiplied into every particle.
    pub fn set_tint(&mut self, tint: Color) {
        self.tint = tint;
    }

    /// The tint.
    pub fn tint(&self) -> Color {
        self.tint
    }

    /// Sets the random seed used from the next restart; zero picks one from the
    /// emitter's handle.
    pub fn set_seed(&mut self, seed: u32) {
        self.seed = seed;
    }

    /// The random seed.
    pub fn seed(&self) -> u32 {
        self.seed
    }

    /// Schedules a restart and resumes emitting.
    pub fn restart(&mut self) {
        self.restart_pending = true;
        self.emitting = true;
    }

    /// Queues extra particles to spawn on the next step.
    pub fn burst(&mut self, count: u32) {
        self.burst_pending = self.burst_pending.saturating_add(count);
    }

    /// Queues a particle with explicit state; ignored beyond the effect amount
    /// limit.
    pub fn emit(&mut self, spawn: ParticleSpawn) {
        if self.pending_spawns.len() < MAX_PENDING_SPAWNS {
            self.pending_spawns.push(spawn);
        }
    }

    /// Deactivates every live particle.
    pub fn clear(&mut self) {
        for particle in self
            .particles
            .iter_mut()
            .chain(self.sub_particles.iter_mut())
        {
            particle.active = false;
        }
        self.alive = 0;
    }

    /// Moves the emitter; its velocity is derived from the motion on the next
    /// step.
    pub fn set_transform(&mut self, transform: Transform) {
        self.transform = transform;
        self.moved = true;
    }

    /// Moves the emitter without implying velocity.
    pub fn teleport(&mut self, transform: Transform) {
        self.transform = transform;
        self.previous_transform = transform;
        self.velocity = Vec3::ZERO;
        self.moved = false;
    }

    /// The world transform.
    pub fn transform(&self) -> &Transform {
        &self.transform
    }

    /// The emitter velocity derived from its motion.
    pub fn velocity(&self) -> Vec3 {
        self.velocity
    }

    /// The field's carried motion.
    pub fn field_state(&self) -> &FieldState {
        &self.field_state
    }

    /// The main particle storage, including inactive slots.
    pub fn particles(&self) -> &[Particle] {
        &self.particles
    }

    /// The sub emitter particle storage, including inactive slots.
    pub fn sub_particles(&self) -> &[Particle] {
        &self.sub_particles
    }

    /// The live particles of both storages, main particles first.
    pub fn live_particles(&self) -> impl Iterator<Item = &Particle> {
        self.particles
            .iter()
            .chain(self.sub_particles.iter())
            .filter(|particle| particle.active)
    }

    /// Whether the effect simulates in the emitter's space, as of the last
    /// advance.
    pub fn is_local(&self) -> bool {
        self.local
    }

    /// The number of live particles.
    pub fn alive(&self) -> u32 {
        self.alive
    }

    /// Whether the emitter is emitting or has live particles.
    pub fn active(&self) -> bool {
        self.emitting || self.alive > 0
    }

    /// Simulated seconds since the last restart.
    pub fn elapsed(&self) -> f32 {
        self.elapsed
    }

    /// The world bounds of live particles, or nothing if there are none.
    pub fn bounds(&self) -> Option<Aabb> {
        let mut result: Option<Aabb> = None;
        let mut include = |point: Vec3, radius: f32| {
            let reach = Vec3::new(radius, radius, radius);
            let found = Aabb::new(point - reach, point + reach);
            result = Some(result.map_or(found, |known| known.merge(&found)));
        };
        for particle in self.particles.iter().filter(|particle| particle.active) {
            let point = if self.local {
                self.transform.transform_point(particle.position)
            } else {
                particle.position
            };
            include(point, particle.size * 0.5);
        }
        for particle in self.sub_particles.iter().filter(|particle| particle.active) {
            include(particle.position, particle.size * 0.5);
        }
        result
    }
}
