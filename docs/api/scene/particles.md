# Particles

```rust
use voxel_engine::particles::{ParticleWorld, Emitter, Particle, ParticleCollider};
```

`voxel_particles::ParticleWorld` owns the loaded [particle effects](particle-effect.md) and the emitters that simulate them, the way the animation world owns clips and players. It is headless and deterministic and knows nothing about `Scene`; the scene owns one and reaches it through `Scene::particles()` and `Scene::particles_mut()`. How a step runs is in [Particles](../../particles.md).

## ParticleWorld

| Member | Notes |
| --- | --- |
| `fn add_effect(&mut self, effect: ParticleEffect, sub_effect: EffectHandle) -> EffectHandle` | Stores a copy, with the effect its sub emitter spawns (`EffectHandle::default()` for none). [Scene particles](scene-particles.md) resolves that for effects loaded from assets. |
| `fn has_effect(&self, EffectHandle) -> bool` | |
| `fn effect(&self, EffectHandle) -> Option<&ParticleEffect>` | `None` for a dead handle. |
| `fn replace_effect(&mut self, EffectHandle, ParticleEffect, sub_effect: EffectHandle) -> bool` | Every emitter using it picks the change up on its next advance, keeping its particles unless `amount` changed. This is how an edit shows live. |
| `fn reload_effect(&mut self, asset: Guid, ParticleEffect, sub_effect: EffectHandle) -> bool` | `replace_effect` on the effect bound to an asset; false when none is bound. |
| `fn destroy_effect(&mut self, EffectHandle)` | Also drops its asset binding. |
| `fn effects(&self) -> &[EffectHandle]` | |
| `fn find_asset_effect(&self, asset: Guid) -> EffectHandle` | The effect bound to an asset, or an invalid handle. |
| `fn bind_asset_effect(&mut self, asset: Guid, EffectHandle)` | |
| `fn sub_effect(&self, EffectHandle) -> EffectHandle` | |
| `fn create_emitter(&mut self) -> EmitterHandle` | |
| `fn has_emitter(&self, EmitterHandle) -> bool` | |
| `fn emitter(&self, EmitterHandle) -> Option<&Emitter>`, `fn emitter_mut(&mut self, EmitterHandle) -> Option<&mut Emitter>` | |
| `fn destroy_emitter(&mut self, EmitterHandle)` | |
| `fn emitters(&self) -> &[EmitterHandle]` | |
| `fn set_wind(&mut self, velocity: Vec3)`, `fn wind(&self) -> Vec3` | The wind, in world space, that effects with a `wind_influence` follow. `Scene::advance_particles` sets it from [`Weather::wind`](weather.md) before every advance; a standalone world keeps whatever was set. Defaults to no wind. |
| `fn advance(&mut self, delta_seconds: f32, collider: Option<&dyn ParticleCollider>, movers: &[ParticleMover])` | Advances every emitter in lockstep sub-steps, in handle order, and refreshes `stats()`. Gas from every emitter pushes against gas from every other. |
| `fn advance_emitter(&mut self, EmitterHandle, delta_seconds: f32, collider: Option<&dyn ParticleCollider>, movers: &[ParticleMover]) -> Result<(), StaleHandle>` | One emitter, whose gas pushes only itself; leaves `stats()` alone. |
| `fn emit(&mut self, EmitterHandle, ParticleSpawn) -> bool` | `Emitter::emit` by handle; false when the handle is not live. |
| `fn stats(&self) -> &ParticleStats` | `emitters`, those `simulating`, live particles (`alive`) and `collisions` in the last whole advance. |

## Emitter

| Member | Notes |
| --- | --- |
| `set_effect` / `effect` | Changing the effect clears the particles and restarts. |
| `set_enabled` / `enabled` | A disabled emitter is neither simulated nor drawn. The component's enabled flag. |
| `set_suspended` / `suspended` | Set by the scene while the owning entity is inactive in the hierarchy. Same effect as disabling, kept separate so the two never overwrite each other. |
| `set_emitting` / `emitting` | Turning emission on after every particle has died restarts the cycle. |
| `set_speed_scale` / `speed_scale` | Scales the simulated time. Zero freezes the emitter in place. |
| `set_amount_ratio` / `amount_ratio` | The fraction of spawns kept, 0 to 1. For a [field effect](particle-effect.md#field) it scales the number of particles drawn, and is the intensity a game drives. |
| `set_tint` / `tint` | A colour every particle's colour is multiplied by, white by default. Applies to particles spawned from now on, and to a field's particles at once. |
| `field_state(&self) -> &FieldState` | What a field effect keeps per emitter: the integrated travel, wind drift, sway phases and clock. A field emitter has no particles in `particles()` and reports `alive()` of 0. |
| `set_seed` / `seed` | Zero draws a fresh seed on each restart; anything else replays exactly. |
| `restart(&mut self)` | Clears the particles, starts a new cycle and turns emission on. |
| `burst(&mut self, count: u32)` | Spawns `count` particles into free slots on the next step, outside the cycle and the amount ratio. |
| `emit(&mut self, spawn: ParticleSpawn)` | Spawns one particle on the next step at `spawn.position`, in the space the effect simulates in, with `spawn.velocity` added to the effect's own and its colour multiplied by `spawn.tint`. The effect's emission shape still scatters it about that point. It is what a game uses to put debris where voxels broke. A spawn with no free slot is dropped. |
| `clear(&mut self)` | Kills every particle without touching the cycle. |
| `set_transform` / `teleport` / `transform` | The scene writes the entity's global transform. `teleport` also resets the velocity estimate, so nothing is inherited from the jump. |
| `velocity(&self) -> Vec3` | Estimated from the transform between advances; feeds `inherit_velocity`. |
| `particles(&self) -> &[Particle]` | The pool, including dead slots. In the emitter's space when the effect uses local coordinates. |
| `live_particles(&self)` | An iterator over the active particles of that pool. |
| `sub_particles(&self) -> &[Particle]` | The sub emitter's pool, always in world space. |
| `alive(&self) -> u32` | Live particles in both pools after the last advance. |
| `active(&self) -> bool` | Emitting, or still has live particles. False once a one-shot effect has finished. |
| `elapsed(&self) -> f32` | Simulated seconds since the last restart. |
| `bounds(&self) -> Option<Aabb>` | The live particles' bounds in world space, grown by their radius. `None` when nothing is alive. |

```rust
pub struct Particle {
    pub position: Vec3,
    pub velocity: Vec3,
    pub origin: Vec3,
    pub axis: Vec3,
    pub color: ParticleColor,
    pub tint: Color,
    pub angle: f32,
    pub spin: f32,
    pub size: f32,
    pub age: f32,
    pub lifetime: f32,
    pub sub_timer: f32,
    pub seed: u32,
    pub active: bool,
}
```

```rust
pub struct FieldState {
    pub travel: Vec3,
    pub drift: Vec3,
    pub phase: Vec3,
    pub clock: f32,
}
```

`ParticleWorld::advance` integrates it for an emitter whose effect is a field: `travel` by the effect's velocity, `drift` by the world's wind times `wind_influence`, `phase` by the sway and twinkle rates, and `clock` by the emitter's scaled time, each wrapped so that it never loses precision. It is all a field emitter has.

```rust
pub struct ParticleSpawn {
    pub position: Vec3,
    pub velocity: Vec3,
    pub tint: Color,
}
```

`tint` is the colour a particle was emitted with, white unless `emit` gave another; `color` is multiplied by it every step. `origin` and `axis` are the emission origin and the emitter's Y axis when the particle spawned, which radial and orbital motion are measured from. `color`, `angle` and `size` are the display values after the last step. `seed` drives every random parameter.

## Collision

```rust
pub struct ParticleContact {
    pub position: Vec3,
    pub normal: Vec3,
}

pub trait ParticleCollider {
    fn sweep(&self, from: Vec3, to: Vec3) -> Option<ParticleContact>;
}
```

A collider reports the first surface a particle's movement segment crosses, in world space. `Scene::advance_particles` supplies one over the scene's active voxel grids; a test or a game can supply its own.

```rust
pub struct ParticleMover {
    pub transform: Transform,
    pub half_extents: Vec3,
    pub velocity: Vec3,
    pub angular_velocity: Vec3,
}
```

A mover is an oriented box moving through gas: `transform` places its centre and orientation, `half_extents` are in metres along its axes, and the two velocities are in m/s and rad/s. Gas within one and a half times its largest half extent is dragged towards the velocity of the box's nearest surface point, by `gas.stir` of the effect and more strongly the nearer it is, and gas inside the box is pushed out through its nearest face. That is what leaves a wake behind a crate thrown through smoke. `Scene::advance_particles` passes every active voxel body moving faster than 0.05 m/s, sized from its grid.

```rust
pub const MAX_STEP_SECONDS: f32 = 1.0 / 60.0;
pub const PREPROCESS_STEP_SECONDS: f32 = 1.0 / 30.0;
```

Deltas longer than `MAX_STEP_SECONDS` are subdivided; `PREPROCESS_STEP_SECONDS` is the step used when an effect is preprocessed.
