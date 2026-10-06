//! The particle world: effects, emitters, wind and the stepping that
//! simulates them.

use voxel_document::{Guid, ParticleEffect, SubEmitterMode};
use voxel_math::{Vec3, clamp, max};
use voxel_slot::tagged::{Handle, SlotMap, StaleHandle};

use crate::effect::{MAX_AMOUNT, is_positive};
use crate::emitter::{Emitter, EmitterHandle};
use crate::field::advance_field;
use crate::gas::{GasBody, GasScratch};
use crate::particle::{
    MAX_STEP_SECONDS, PREPROCESS_STEP_SECONDS, Particle, ParticleCollider, ParticleMover,
    ParticleSpawn, ParticleStats,
};
use crate::random::{mix_bits, unit_random};
use crate::sim::{
    Outcome, SALT_PHASE, StepContext, apply_display, integrate, spawn, uniform_scale,
};

/// The kind marker of effect handles.
#[derive(Clone, Copy, Debug)]
pub struct EffectTag;

/// A handle to an effect of a [`ParticleWorld`].
pub type EffectHandle = Handle<EffectTag>;

/// The constant that separates the emitter index from its seed.
const GOLDEN: u32 = 0x9E37_79B9;

/// A stored effect with its sub effect handle and version.
#[derive(Debug)]
struct EffectSlot {
    /// The authored effect.
    asset: ParticleEffect,
    /// The effect its sub emitter spawns.
    sub: EffectHandle,
    /// Changes whenever the effect is added or replaced.
    version: u64,
}

/// One emitter's work for the current update.
struct Plan {
    /// The emitter.
    emitter: EmitterHandle,
    /// The emitter's effect.
    effect: EffectHandle,
    /// The effect of the sub emitter, if it is live.
    sub: Option<EffectHandle>,
    /// The step length after the speed scale.
    scaled: f32,
    /// Where the emission origin starts.
    start: Vec3,
    /// Where the emission origin ends.
    end: Vec3,
}

/// The simulation state that stepping reads and writes besides the emitters.
#[derive(Default)]
struct Sim {
    /// The wind velocity.
    wind: Vec3,
    /// The counters of the current advance.
    stats: ParticleStats,
}

/// Where a sub emitter particle is born.
struct SubOrigin {
    /// World position.
    position: Vec3,
    /// World velocity of the parent.
    velocity: Vec3,
}

/// Owns particle effects and emitters and simulates them.
#[derive(Default)]
pub struct ParticleWorld {
    /// The wind and the counters.
    sim: Sim,
    /// The effects.
    effects: SlotMap<EffectSlot, crate::world::EffectTag>,
    /// The emitters.
    emitters: SlotMap<Emitter, crate::emitter::EmitterTag>,
    /// The effect each asset is bound to.
    asset_effects: Vec<(Guid, EffectHandle)>,
    /// The buffers of the gas solver.
    gas: GasScratch,
    /// The next effect version.
    next_version: u64,
}

/// Finds the next inactive particle at the cursor and advances the cursor.
fn free_particle(particles: &[Particle], cursor: &mut u32) -> Option<usize> {
    let pool = particles.len() as u32;
    for probe in 0..pool {
        let index = (cursor.wrapping_add(probe)) % pool;
        if !particles[index as usize].active {
            *cursor = (index + 1) % pool;
            return Some(index as usize);
        }
    }
    None
}

impl Sim {
    /// Spawns the parent effect's sub emitter particles at `origin` from the
    /// free sub particle slots.
    fn emit_sub(
        &self,
        emitter: &mut Emitter,
        parent: &ParticleEffect,
        sub: &EffectSlot,
        origin: &SubOrigin,
        collider: Option<&dyn ParticleCollider>,
    ) {
        if emitter.sub_particles.is_empty() {
            return;
        }
        let context = StepContext::at_point(&sub.asset, collider, origin.position, emitter.elapsed);
        let pool = emitter.sub_particles.len() as u32;
        for _ in 0..parent.sub_emitter.amount {
            let found = (0..pool)
                .map(|probe| emitter.sub_cursor.wrapping_add(probe) % pool)
                .find(|index| !emitter.sub_particles[*index as usize].active);
            let Some(found) = found else {
                return;
            };
            emitter.sub_cursor = (found + 1) % pool;
            let seed = mix_bits(
                emitter.current_seed ^ mix_bits(0xB529_7A4D_u32.wrapping_add(emitter.bursts)),
            );
            emitter.bursts = emitter.bursts.wrapping_add(1);
            let particle = &mut emitter.sub_particles[found as usize];
            if spawn(particle, seed, &context) && parent.sub_emitter.keep_velocity {
                particle.velocity += origin.velocity;
            }
        }
    }

    /// Counts a collision and spawns sub emitter particles according to the
    /// sub emitter mode.
    #[allow(
        clippy::too_many_arguments,
        reason = "mirrors the reaction step of the particle model"
    )]
    fn react(
        &mut self,
        emitter: &mut Emitter,
        parent: &ParticleEffect,
        sub: Option<&EffectSlot>,
        particle: &mut Particle,
        outcome: &Outcome,
        step_seconds: f32,
        context: &StepContext<'_>,
    ) {
        if outcome.collided {
            self.stats.collisions += 1;
        }
        let Some(sub) = sub else {
            return;
        };
        let collider = context.collider;
        match parent.sub_emitter.mode {
            SubEmitterMode::AtEnd => {
                if outcome.died && !outcome.collided {
                    let origin = SubOrigin {
                        position: outcome.position,
                        velocity: outcome.velocity,
                    };
                    self.emit_sub(emitter, parent, sub, &origin, collider);
                }
            }
            SubEmitterMode::AtCollision => {
                if outcome.collided {
                    let origin = SubOrigin {
                        position: outcome.position,
                        velocity: outcome.velocity,
                    };
                    self.emit_sub(emitter, parent, sub, &origin, collider);
                }
            }
            SubEmitterMode::Constant => {
                if !particle.active {
                    return;
                }
                let interval = 1.0 / max(parent.sub_emitter.frequency, 1e-3);
                particle.sub_timer += step_seconds;
                while particle.sub_timer >= interval {
                    particle.sub_timer -= interval;
                    let origin = SubOrigin {
                        position: context.world_point(particle.position),
                        velocity: context.world_vector(particle.velocity),
                    };
                    self.emit_sub(emitter, parent, sub, &origin, collider);
                }
            }
            SubEmitterMode::Disabled => {}
        }
    }

    /// Advances one emitter by `step_seconds`: integrates particles, emits new
    /// ones, then bursts and requested spawns.
    fn step(
        &mut self,
        emitter: &mut Emitter,
        slot: &EffectSlot,
        sub: Option<&EffectSlot>,
        step_seconds: f32,
        origin: Vec3,
        collider: Option<&dyn ParticleCollider>,
    ) {
        let effect = &slot.asset;
        let local = effect.local_coords;
        let context = StepContext {
            effect,
            collider,
            emission: voxel_math::Transform::new(emitter.transform.basis, origin),
            to_world: emitter.transform,
            emitter_velocity: emitter.velocity,
            time: emitter.elapsed,
            amount_ratio: clamp(emitter.amount_ratio, 0.0, 1.0),
            local,
            size_scale: if local {
                uniform_scale(&emitter.transform.basis)
            } else {
                1.0
            },
            wind: if local {
                emitter.transform.inverse_orthonormal().basis * self.wind
            } else {
                self.wind
            },
            tint: emitter.tint,
        };
        let mut particles = std::mem::take(&mut emitter.particles);
        for particle in &mut particles {
            if !particle.active {
                continue;
            }
            let outcome = integrate(particle, step_seconds, &context);
            self.react(
                emitter,
                effect,
                sub,
                particle,
                &outcome,
                step_seconds,
                &context,
            );
        }
        if let Some(sub) = sub {
            let mut sub_context =
                StepContext::at_point(&sub.asset, collider, Vec3::ZERO, emitter.elapsed);
            sub_context.wind = self.wind;
            sub_context.tint = emitter.tint;
            sub_context.emission = voxel_math::Transform::IDENTITY;
            for particle in &mut emitter.sub_particles {
                if particle.active {
                    let outcome = integrate(particle, step_seconds, &sub_context);
                    if outcome.collided {
                        self.stats.collisions += 1;
                    }
                }
            }
        }

        let amount = particles.len() as u32;
        let lifetime = max(effect.lifetime, 1e-4);
        if emitter.emitting && amount > 0 {
            let previous = emitter.phase;
            let mut phase = previous + (step_seconds / lifetime);
            let wrapped = phase >= 1.0;
            if wrapped {
                phase %= 1.0;
            }
            let mut intervals: [Option<(f32, f32, f32, u64)>; 2] = [None, None];
            if wrapped {
                intervals[0] = Some((previous, 1.0, 1.0 + phase, emitter.cycle));
                if !effect.one_shot {
                    intervals[1] = Some((0.0, phase, phase, emitter.cycle + 1));
                }
            } else {
                intervals[0] = Some((previous, phase, phase, emitter.cycle));
            }
            for (from, to, remaining, cycle) in intervals.into_iter().flatten() {
                for index in 0..amount {
                    let number = cycle
                        .wrapping_mul(u64::from(amount))
                        .wrapping_add(u64::from(index)) as u32;
                    let seed = mix_bits(emitter.current_seed ^ mix_bits(number));
                    let mut restart_phase = index as f32 / amount as f32;
                    if effect.randomness > 0.0 {
                        restart_phase +=
                            effect.randomness * unit_random(seed, SALT_PHASE) / amount as f32;
                    }
                    restart_phase *= 1.0 - effect.explosiveness;
                    if restart_phase < from || restart_phase >= to {
                        continue;
                    }
                    let particle = &mut particles[index as usize];
                    if !spawn(particle, seed, &context) {
                        continue;
                    }
                    let local_delta =
                        clamp((remaining - restart_phase) * lifetime, 0.0, step_seconds);
                    let outcome = integrate(particle, local_delta, &context);
                    self.react(
                        emitter,
                        effect,
                        sub,
                        particle,
                        &outcome,
                        local_delta,
                        &context,
                    );
                }
            }
            emitter.phase = phase;
            if wrapped {
                emitter.cycle += 1;
                if effect.one_shot {
                    emitter.emitting = false;
                    emitter.phase = 0.0;
                }
            }
        }

        let mut burst_context = context;
        burst_context.amount_ratio = 1.0;
        while emitter.burst_pending > 0 && amount > 0 {
            emitter.burst_pending -= 1;
            let Some(free) = free_particle(&particles, &mut emitter.emit_cursor) else {
                emitter.burst_pending = 0;
                break;
            };
            let seed = mix_bits(
                emitter.current_seed ^ mix_bits(0x68E3_1DA4_u32.wrapping_add(emitter.bursts)),
            );
            emitter.bursts = emitter.bursts.wrapping_add(1);
            spawn(&mut particles[free], seed, &burst_context);
        }
        let requests = std::mem::take(&mut emitter.pending_spawns);
        for request in &requests {
            let Some(free) = free_particle(&particles, &mut emitter.emit_cursor) else {
                break;
            };
            let seed = mix_bits(
                emitter.current_seed ^ mix_bits(0x3C6E_F372_u32.wrapping_add(emitter.bursts)),
            );
            emitter.bursts = emitter.bursts.wrapping_add(1);
            let slot_particle = &mut particles[free];
            if !spawn(slot_particle, seed, &burst_context) {
                continue;
            }
            let base = if local {
                Vec3::ZERO
            } else {
                burst_context.emission.origin
            };
            slot_particle.position = request.position + (slot_particle.position - base);
            slot_particle.origin = request.position;
            slot_particle.velocity += request.velocity;
            slot_particle.tint = request.tint;
            apply_display(slot_particle, &burst_context);
        }
        emitter.pending_spawns = requests;
        emitter.pending_spawns.clear();
        emitter.particles = particles;
        emitter.elapsed += step_seconds;
    }

    /// Clears an emitter's particles and timing, picks a new seed and runs the
    /// effect's preprocess steps.
    fn restart(
        &mut self,
        handle: EmitterHandle,
        emitter: &mut Emitter,
        slot: &EffectSlot,
        sub: Option<&EffectSlot>,
    ) {
        emitter.restart_pending = false;
        for particle in emitter
            .particles
            .iter_mut()
            .chain(emitter.sub_particles.iter_mut())
        {
            *particle = Particle::default();
        }
        emitter.phase = 0.0;
        emitter.cycle = 0;
        emitter.elapsed = 0.0;
        emitter.idle = 0.0;
        emitter.bursts = 0;
        emitter.sub_cursor = 0;
        emitter.restarts = emitter.restarts.wrapping_add(1);
        emitter.current_seed = if emitter.seed != 0 {
            emitter.seed
        } else {
            mix_bits(
                handle.index.wrapping_mul(GOLDEN)
                    ^ mix_bits(emitter.restarts.wrapping_add(handle.generation << 20)),
            )
        };
        let preprocess = slot.asset.preprocess;
        if preprocess <= 0.0 {
            return;
        }
        let steps = (preprocess / PREPROCESS_STEP_SECONDS).ceil() as u32;
        let step_seconds = preprocess / steps as f32;
        for _ in 0..steps {
            let origin = emitter.transform.origin;
            self.step(emitter, slot, sub, step_seconds, origin, None);
        }
    }

    /// Syncs an emitter with its effect, restarts it when needed and returns
    /// its plan, or nothing when it has nothing to simulate this update.
    fn prepare(
        &mut self,
        effects: &SlotMap<EffectSlot, EffectTag>,
        handle: EmitterHandle,
        emitter: &mut Emitter,
        delta_seconds: f32,
    ) -> Option<Plan> {
        let Some(slot) = effects.find(emitter.effect) else {
            emitter.particles.clear();
            emitter.sub_particles.clear();
            emitter.alive = 0;
            emitter.previous_transform = emitter.transform;
            return None;
        };
        let effect = &slot.asset;
        if effect.field.enabled {
            emitter.particles.clear();
            emitter.sub_particles.clear();
            emitter.alive = 0;
            emitter.effect_version = slot.version;
            emitter.sub_version = 0;
            emitter.previous_transform = emitter.transform;
            emitter.restart_pending = true;
            if emitter.enabled && !emitter.suspended {
                let seconds = delta_seconds * max(emitter.speed_scale, 0.0);
                advance_field(
                    &effect.field,
                    self.wind * effect.wind_influence,
                    seconds,
                    &mut emitter.field_state,
                );
                emitter.elapsed += seconds;
            }
            return None;
        }
        let sub_handle = (effect.sub_emitter.mode != SubEmitterMode::Disabled
            && effects.contains(slot.sub))
        .then_some(slot.sub);
        let sub = sub_handle.and_then(|found| effects.find(found));
        let sub_version = sub.map_or(0, |found| found.version);
        emitter.local = effect.local_coords;
        if emitter.effect_version != slot.version || emitter.sub_version != sub_version {
            let amount = effect.amount.min(MAX_AMOUNT) as usize;
            if emitter.particles.len() != amount {
                emitter.particles.clear();
                emitter.particles.resize(amount, Particle::default());
                emitter.restart_pending = true;
            }
            let sub_amount = sub.map_or(0, |found| found.asset.amount.min(MAX_AMOUNT) as usize);
            if emitter.sub_particles.len() != sub_amount {
                emitter.sub_particles.clear();
                emitter
                    .sub_particles
                    .resize(sub_amount, Particle::default());
            }
            emitter.effect_version = slot.version;
            emitter.sub_version = sub_version;
        }
        if emitter.restart_pending {
            self.restart(handle, emitter, slot, sub);
        }
        if !emitter.enabled || emitter.suspended {
            emitter.previous_transform = emitter.transform;
            return None;
        }
        if delta_seconds > 0.0 && emitter.moved {
            emitter.velocity =
                (emitter.transform.origin - emitter.previous_transform.origin) / delta_seconds;
        } else if !emitter.moved {
            emitter.velocity = Vec3::ZERO;
        }
        emitter.moved = false;
        Some(Plan {
            emitter: handle,
            effect: emitter.effect,
            sub: sub_handle,
            scaled: delta_seconds * max(emitter.speed_scale, 0.0),
            start: emitter.previous_transform.origin,
            end: emitter.transform.origin,
        })
    }
}

/// Records the emitter's transform, counts live particles and tracks idle
/// time.
fn finish(emitter: &mut Emitter, delta_seconds: f32) {
    emitter.previous_transform = emitter.transform;
    let alive = emitter
        .particles
        .iter()
        .chain(emitter.sub_particles.iter())
        .filter(|particle| particle.active)
        .count() as u32;
    emitter.alive = alive;
    emitter.idle = if !emitter.emitting && alive == 0 {
        emitter.idle + delta_seconds
    } else {
        0.0
    };
}

impl ParticleWorld {
    /// Creates an empty world.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers an effect with the effect its sub emitter spawns, if any.
    pub fn add_effect(&mut self, effect: ParticleEffect, sub_effect: EffectHandle) -> EffectHandle {
        self.next_version += 1;
        self.effects.emplace(EffectSlot {
            asset: effect,
            sub: sub_effect,
            version: self.next_version,
        })
    }

    /// Whether a handle refers to a live effect.
    pub fn has_effect(&self, handle: EffectHandle) -> bool {
        self.effects.contains(handle)
    }

    /// Looks up an effect.
    pub fn effect(&self, handle: EffectHandle) -> Option<&ParticleEffect> {
        self.effects.find(handle).map(|slot| &slot.asset)
    }

    /// Replaces an effect's data in place, so emitters pick up the change.
    /// Returns false if the handle is not live.
    pub fn replace_effect(
        &mut self,
        handle: EffectHandle,
        effect: ParticleEffect,
        sub_effect: EffectHandle,
    ) -> bool {
        self.next_version += 1;
        let version = self.next_version;
        let Some(slot) = self.effects.find_mut(handle) else {
            return false;
        };
        slot.asset = effect;
        slot.sub = sub_effect;
        slot.version = version;
        true
    }

    /// Removes an effect and its asset bindings.
    pub fn destroy_effect(&mut self, handle: EffectHandle) {
        let _ = self.effects.erase(handle);
        self.asset_effects.retain(|entry| entry.1 != handle);
    }

    /// The handles of all live effects.
    pub fn effects(&self) -> &[EffectHandle] {
        self.effects.handles()
    }

    /// Finds the live effect bound to an asset; an invalid handle if unbound or
    /// destroyed.
    pub fn find_asset_effect(&self, asset: Guid) -> EffectHandle {
        self.asset_effects
            .iter()
            .find(|(known, handle)| *known == asset && self.effects.contains(*handle))
            .map_or_else(EffectHandle::default, |(_, handle)| *handle)
    }

    /// Binds an asset id to an effect, replacing any earlier binding of that
    /// asset.
    pub fn bind_asset_effect(&mut self, asset: Guid, handle: EffectHandle) {
        self.asset_effects.retain(|entry| entry.0 != asset);
        self.asset_effects.push((asset, handle));
    }

    /// The sub emitter effect of an effect, or an invalid handle if none or
    /// not live.
    pub fn sub_effect(&self, handle: EffectHandle) -> EffectHandle {
        self.effects
            .find(handle)
            .map_or_else(EffectHandle::default, |slot| slot.sub)
    }

    /// Replaces the effect bound to an asset with a freshly loaded one,
    /// keeping the handle; does nothing if the asset is not bound. Returns
    /// whether an effect was replaced.
    pub fn reload_effect(
        &mut self,
        asset: Guid,
        effect: ParticleEffect,
        sub_effect: EffectHandle,
    ) -> bool {
        let handle = self.find_asset_effect(asset);
        handle.valid() && self.replace_effect(handle, effect, sub_effect)
    }

    /// Creates an emitter and returns its handle.
    pub fn create_emitter(&mut self) -> EmitterHandle {
        self.emitters.emplace(Emitter::default())
    }

    /// Whether a handle refers to a live emitter.
    pub fn has_emitter(&self, handle: EmitterHandle) -> bool {
        self.emitters.contains(handle)
    }

    /// Looks up an emitter.
    pub fn emitter(&self, handle: EmitterHandle) -> Option<&Emitter> {
        self.emitters.find(handle)
    }

    /// Looks up an emitter mutably.
    pub fn emitter_mut(&mut self, handle: EmitterHandle) -> Option<&mut Emitter> {
        self.emitters.find_mut(handle)
    }

    /// Destroys an emitter.
    pub fn destroy_emitter(&mut self, handle: EmitterHandle) {
        let _ = self.emitters.erase(handle);
    }

    /// The handles of all live emitters.
    pub fn emitters(&self) -> &[EmitterHandle] {
        self.emitters.handles()
    }

    /// Sets the wind velocity applied to wind influenced particles.
    pub fn set_wind(&mut self, velocity: Vec3) {
        self.sim.wind = velocity;
    }

    /// The wind velocity.
    pub fn wind(&self) -> Vec3 {
        self.sim.wind
    }

    /// The counters of the last world advance.
    pub fn stats(&self) -> &ParticleStats {
        &self.sim.stats
    }

    /// Simulates every emitter in handle index order and refreshes the stats.
    pub fn advance(
        &mut self,
        delta_seconds: f32,
        collider: Option<&dyn ParticleCollider>,
        movers: &[ParticleMover],
    ) {
        self.sim.stats = ParticleStats::default();
        let mut ordered: Vec<EmitterHandle> = self.emitters.handles().to_vec();
        ordered.sort_by_key(|handle| handle.index);
        self.advance_group(&ordered, delta_seconds, collider, movers);
        for handle in ordered {
            let Some(emitter) = self.emitters.find(handle) else {
                continue;
            };
            self.sim.stats.emitters += 1;
            self.sim.stats.alive += emitter.alive;
            if emitter.enabled && !emitter.suspended && emitter.active() {
                self.sim.stats.simulating += 1;
            }
        }
    }

    /// Simulates a single emitter.
    ///
    /// # Errors
    ///
    /// Returns [`StaleHandle`] if the handle is not live.
    pub fn advance_emitter(
        &mut self,
        handle: EmitterHandle,
        delta_seconds: f32,
        collider: Option<&dyn ParticleCollider>,
        movers: &[ParticleMover],
    ) -> Result<(), StaleHandle> {
        if !self.emitters.contains(handle) {
            return Err(StaleHandle);
        }
        self.advance_group(&[handle], delta_seconds, collider, movers);
        Ok(())
    }

    /// Advances a group of emitters in shared substeps, resolving gas between
    /// substeps.
    fn advance_group(
        &mut self,
        handles: &[EmitterHandle],
        delta_seconds: f32,
        collider: Option<&dyn ParticleCollider>,
        movers: &[ParticleMover],
    ) {
        let mut plans: Vec<Plan> = Vec::new();
        let mut longest = 0.0_f32;
        for &handle in handles {
            let Some(emitter) = self.emitters.find_mut(handle) else {
                continue;
            };
            let Some(plan) = self
                .sim
                .prepare(&self.effects, handle, emitter, delta_seconds)
            else {
                continue;
            };
            longest = max(longest, plan.scaled);
            plans.push(plan);
        }
        let steps = max((longest / MAX_STEP_SECONDS).ceil(), 1.0) as u32;
        if longest > 0.0 {
            for index in 0..steps {
                self.gather_gas(&plans, steps);
                if !self.gas.bodies.is_empty() {
                    self.resolve_gas(movers);
                }
                let fraction = (index + 1) as f32 / steps as f32;
                for plan in &plans {
                    if !is_positive(plan.scaled) {
                        continue;
                    }
                    let (Some(slot), Some(emitter)) = (
                        self.effects.find(plan.effect),
                        self.emitters.find_mut(plan.emitter),
                    ) else {
                        continue;
                    };
                    let sub = plan.sub.and_then(|found| self.effects.find(found));
                    self.sim.step(
                        emitter,
                        slot,
                        sub,
                        plan.scaled / steps as f32,
                        plan.start.lerp(plan.end, fraction),
                        collider,
                    );
                }
            }
        }
        for plan in &plans {
            if let Some(emitter) = self.emitters.find_mut(plan.emitter) {
                finish(emitter, delta_seconds);
            }
        }
    }

    /// Collects the active particles of all gas effects in the plans into the
    /// gas scratch, with the time per substep.
    fn gather_gas(&mut self, plans: &[Plan], steps: u32) {
        self.gas.bodies.clear();
        for plan in plans {
            let Some(slot) = self.effects.find(plan.effect) else {
                continue;
            };
            let effect = &slot.asset;
            if !effect.gas.enabled || !is_positive(plan.scaled) {
                continue;
            }
            let Some(emitter) = self.emitters.find(plan.emitter) else {
                continue;
            };
            let local = effect.local_coords;
            let scale = if local {
                uniform_scale(&emitter.transform.basis)
            } else {
                1.0
            };
            for (index, particle) in emitter.particles.iter().enumerate() {
                if !particle.active {
                    continue;
                }
                self.gas.bodies.push(GasBody {
                    emitter: plan.emitter,
                    particle: index,
                    seed: particle.seed,
                    gas: effect.gas.clone(),
                    to_world: local.then_some(emitter.transform),
                    position: if local {
                        emitter.transform.transform_point(particle.position)
                    } else {
                        particle.position
                    },
                    velocity: if local {
                        emitter.transform.basis * particle.velocity
                    } else {
                        particle.velocity
                    },
                    size: particle.size * scale,
                    step: plan.scaled / steps as f32,
                });
            }
        }
    }

    /// Runs the gas solver and writes the results back to the particles.
    fn resolve_gas(&mut self, movers: &[ParticleMover]) {
        self.gas.resolve(movers);
        for body in &self.gas.bodies {
            let Some(emitter) = self.emitters.find_mut(body.emitter) else {
                continue;
            };
            let Some(particle) = emitter.particles.get_mut(body.particle) else {
                continue;
            };
            if let Some(to_world) = body.to_world {
                let to_local = to_world.basis.inverse();
                particle.velocity = to_local * body.velocity;
                particle.position = to_local * (body.position - to_world.origin);
            } else {
                particle.velocity = body.velocity;
                particle.position = body.position;
            }
        }
    }
}

impl ParticleWorld {
    /// Queues a particle with explicit state on an emitter. Returns false if
    /// the handle is not live.
    pub fn emit(&mut self, handle: EmitterHandle, spawn: ParticleSpawn) -> bool {
        self.emitters.find_mut(handle).is_some_and(|emitter| {
            emitter.emit(spawn);
            true
        })
    }
}
