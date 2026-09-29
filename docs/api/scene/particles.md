# Particles

```cpp
#include <voxel/particles.hpp>
```

`ParticleWorld` owns the loaded [particle effects](particle-effect.md) and the
emitters that simulate them, the way `AnimationWorld` owns clips and players.
It is headless and deterministic and knows nothing about `Scene`; the scene owns
one and reaches it through `Scene::particles()`. How a step runs is in
[Particles](../../particles.md).

## ParticleWorld

| Member | Notes |
| --- | --- |
| `ParticleEffectHandle add_effect(ParticleEffectAsset effect, ParticleEffectHandle sub_effect = {})` | Stores a copy, with the effect its sub emitter spawns. [Scene particles](scene-particles.md) resolves that for effects loaded from assets. |
| `bool has_effect(ParticleEffectHandle) const noexcept` | |
| `const ParticleEffectAsset& effect(ParticleEffectHandle) const` | Throws for a dead handle. |
| `void replace_effect(ParticleEffectHandle, ParticleEffectAsset, ParticleEffectHandle sub_effect = {})` | Every emitter using it picks the change up on its next advance, keeping its particles unless `amount` changed. This is how an edit shows live. |
| `void destroy_effect(ParticleEffectHandle)` | Also drops its asset binding. |
| `std::span<const ParticleEffectHandle> effects() const noexcept` | |
| `ParticleEffectHandle find_asset_effect(Guid asset) const noexcept` | The effect bound to an asset, or an invalid handle. |
| `void bind_asset_effect(Guid asset, ParticleEffectHandle)` | |
| `ParticleEffectHandle sub_effect(ParticleEffectHandle) const noexcept` | |
| `ParticleEmitterHandle create_emitter()` | |
| `bool has_emitter(ParticleEmitterHandle) const noexcept` | |
| `ParticleEmitter& emitter(ParticleEmitterHandle)` | Const overload available. |
| `void destroy_emitter(ParticleEmitterHandle)` | |
| `std::span<const ParticleEmitterHandle> emitters() const noexcept` | |
| `void set_wind(Vec3 velocity) noexcept`, `Vec3 wind() const noexcept` | The wind, in world space, that effects with a `wind_influence` follow. `Scene::advance_particles` sets it from [`Weather::wind`](weather.md) before every advance; a standalone world keeps whatever was set. Defaults to no wind. |
| `void advance(float delta_seconds, const ParticleCollider* collider = nullptr, std::span<const ParticleMover> movers = {})` | Advances every emitter in lockstep sub-steps, in handle order, and refreshes `stats()`. Gas from every emitter pushes against gas from every other. |
| `void advance(ParticleEmitterHandle, float delta_seconds, const ParticleCollider* collider = nullptr, std::span<const ParticleMover> movers = {})` | One emitter, whose gas pushes only itself; leaves `stats()` alone. |
| `const ParticleStats& stats() const noexcept` | Emitters, those still active, live particles and collisions in the last whole advance. |

## ParticleEmitter

| Member | Notes |
| --- | --- |
| `set_effect` / `effect` | Changing the effect clears the particles and restarts. |
| `set_enabled` / `enabled` | A disabled emitter is neither simulated nor drawn. The component's enabled flag. |
| `set_suspended` / `suspended` | Set by the scene while the owning entity is inactive in the hierarchy. Same effect as disabling, kept separate so the two never overwrite each other. |
| `set_emitting` / `emitting` | Turning emission on after every particle has died restarts the cycle. |
| `set_speed_scale` / `speed_scale` | Scales the simulated time. Zero freezes the emitter in place. |
| `set_amount_ratio` / `amount_ratio` | The fraction of spawns kept, 0 to 1. For a [field effect](particle-effect.md#field) it scales the number of particles drawn, and is the intensity a game drives. |
| `set_tint` / `tint` | A colour every particle's colour is multiplied by, white by default. Applies to particles spawned from now on, and to a field's particles at once. |
| `const ParticleFieldState& field_state() const noexcept` | What a field effect keeps per emitter: the integrated travel, wind drift, sway phases and clock. Empty of particles: a field emitter has none in `particles()` and reports `alive()` of 0. |
| `set_seed` / `seed` | Zero draws a fresh seed on each restart; anything else replays exactly. |
| `void restart() noexcept` | Clears the particles, starts a new cycle and turns emission on. |
| `void burst(std::uint32_t count) noexcept` | Spawns `count` particles into free slots on the next step, outside the cycle and the amount ratio. |
| `void emit(const ParticleSpawn& spawn)` | Spawns one particle on the next step at `spawn.position`, in the space the effect simulates in, with `spawn.velocity` added to the effect's own and its colour multiplied by `spawn.tint`. The effect's emission shape still scatters it about that point. The counterpart of Godot's `emit_particle`, and what a game uses to put debris where voxels broke. A spawn with no free slot is dropped. |
| `void clear() noexcept` | Kills every particle without touching the cycle. |
| `set_transform` / `teleport` / `transform` | The scene writes the entity's global transform. `teleport` also resets the velocity estimate, so nothing is inherited from the jump. |
| `Vec3 velocity() const noexcept` | Estimated from the transform between advances; feeds `inherit_velocity`. |
| `std::span<const Particle> particles() const noexcept` | The pool, including dead slots. In the emitter's space when the effect uses local coordinates. |
| `std::span<const Particle> sub_particles() const noexcept` | The sub emitter's pool, always in world space. |
| `std::uint32_t alive() const noexcept` | Live particles in both pools after the last advance. |
| `bool active() const noexcept` | Emitting, or still has live particles. False once a one-shot effect has finished. |
| `float elapsed() const noexcept` | Simulated seconds since the last restart. |
| `std::optional<Aabb> bounds() const noexcept` | The live particles' bounds in world space, grown by their radius. Empty when nothing is alive. |

```cpp
struct Particle {
    Vec3 position{};
    Vec3 velocity{};
    Vec3 origin{};
    Vec3 axis{0.0F, 1.0F, 0.0F};
    ParticleColor color{};
    Color tint{};
    float angle{};
    float spin{};
    float size{};
    float age{};
    float lifetime{};
    float sub_timer{};
    std::uint32_t seed{};
    bool active{};
};
```

```cpp
struct ParticleFieldState {
    Vec3 travel{};
    Vec3 drift{};
    Vec3 phase{};
    float clock{};
};
```

`ParticleWorld::advance` integrates it for an emitter whose effect is a field:
`travel` by the effect's velocity, `drift` by the world's wind times
`wind_influence`, `phase` by the sway and twinkle rates, and `clock` by the
emitter's scaled time, each wrapped so that it never loses precision. It is all
a field emitter has.

```cpp
struct ParticleSpawn {
    Vec3 position{};
    Vec3 velocity{};
    Color tint{};
};
```

`tint` is the colour a particle was emitted with, white unless `emit` gave
another; `color` is multiplied by it every step. `origin` and `axis` are the emission origin and the emitter's Y axis when the
particle spawned, which radial and orbital motion are measured from. `color`,
`angle` and `size` are the display values after the last step. `seed` drives
every random parameter.

## Collision

```cpp
struct ParticleContact {
    Vec3 position{};
    Vec3 normal{};
};

class ParticleCollider {
  public:
    virtual std::optional<ParticleContact> sweep(Vec3 from, Vec3 to) const = 0;
};
```

A collider reports the first surface a particle's movement segment crosses, in
world space. `Scene::advance_particles` supplies one over the scene's active
voxel grids; a test or a game can supply its own.

```cpp
struct ParticleMover {
    Transform transform{};
    Vec3 half_extents{};
    Vec3 velocity{};
    Vec3 angular_velocity{};
};
```

A mover is an oriented box moving through gas: `transform` places its centre
and orientation, `half_extents` are in metres along its axes, and the two
velocities are in m/s and rad/s. Gas within one and a half times its largest
half extent is dragged towards the velocity of the box's nearest surface point,
by `gas.stir` of the effect and more strongly the nearer it is, and gas inside
the box is pushed out through its nearest face. That is what leaves a wake
behind a crate thrown through smoke. `Scene::advance_particles` passes every
active voxel body moving faster than 0.05 m/s, sized from its grid.

```cpp
inline constexpr float particle_max_step_seconds = 1.0F / 60.0F;
inline constexpr float particle_preprocess_step_seconds = 1.0F / 30.0F;
```
