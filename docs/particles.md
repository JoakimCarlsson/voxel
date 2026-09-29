# Particles

Particle effects follow Godot's `GPUParticles3D` and `ParticleProcessMaterial`
closely enough that an effect built in one reads the same in the other: a fixed
pool of particles, one emission cycle per lifetime, randomised parameters with
optional curves over each particle's life, and the same order of operations
each step. The difference is where they run. Here the simulation is on the CPU,
in the headless `vfx/` layer, so it is deterministic, tested without a device,
and collides with voxel grids exactly. Only lighting and drawing reach the GPU.

The public types are in [ParticleWorld](api/scene/particles.md),
[particle effects](api/scene/particle-effect.md) and
[scene particles](api/scene/scene-particles.md).

## Effects, emitters and particles

An effect is a `.particles` asset, the counterpart of a
`ParticleProcessMaterial` plus the node's timing and draw settings. It is JSON
with a `.meta` sidecar, loaded through `AssetLibrary::particle_effect`, and
shared: `particle_effect_handle` loads it into the scene's `ParticleWorld`
once, keyed by the asset `Guid`, however many emitters use it.

An emitter is the `voxel.particle_emitter` component, the counterpart of the
`GPUParticles3D` node. It names an effect and carries what varies per
placement: `emitting`, `speed_scale`, `amount_ratio` and `seed`. Its transform
is the entity's, delivered through the same consumer path as a light's, so a
parented or physics-driven emitter moves with its body and a rigid body's
interpolated pose is what particles spawn from.

Each emitter owns a pool of `amount` particles and, when its effect has a sub
emitter, a second pool sized by the sub effect's `amount`.

## Emission timing

Emission is phase-driven, as in Godot's `particles.glsl`. The emitter's phase
advances by `delta / lifetime` and wraps once per cycle. Particle *i* restarts
when the phase crosses

```text
restart = (i / amount + randomness * rand(cycle, i) / amount) * (1 - explosiveness)
```

so `explosiveness` 0 spreads the pool evenly over the cycle and 1 emits every
slot at once, and `randomness` jitters each slot's start. A particle spawned
part-way through a step is advanced only by the part of the step after its
start, which keeps trails from a fast emitter continuous. The emitter's origin
is interpolated across the sub-steps of a frame for the same reason.

`one_shot` emits one cycle and then clears `emitting`; `restart()` starts a new
cycle and a new seed. `preprocess` simulates that many seconds, in steps of
`particle_preprocess_step_seconds`, the moment an emitter restarts, so a torch
is already burning when a scene opens. `amount_ratio` culls a fraction of spawns
without resizing the pool, and `burst(count)` fills free slots immediately,
outside the cycle, for impacts a game triggers.

A frame is simulated in sub-steps of at most `particle_max_step_seconds` (1/60
s), scaled by the emitter's `speed_scale`. A seed of zero draws a new seed from
the emitter's handle and restart count; any other seed replays the same effect
exactly.

## Per-particle randomness

A particle stores its seed, not its random values. Every randomised parameter
is `lerp(minimum, maximum, rand(seed, parameter))` multiplied by the parameter's
curve sampled at `age / lifetime`, recomputed each step, which is Godot's
design and why a curve edited live changes particles already in flight. The
twelve parameters are listed in [particle effects](api/scene/particle-effect.md).
An empty curve is the constant 1.

## One step

In order, for each live particle:

1. Age, and death at `lifetime * (1 - lifetime_randomness * rand)`.
2. Force: gravity, linear acceleration along the velocity, radial acceleration
   away from the emission origin, tangential acceleration around the emitter's
   Y axis. Integrated explicitly into the velocity. Then the wind, for an
   effect with a `wind_influence`: the horizontal velocity moves towards the
   wind's at `wind_influence * 2` per second.
3. Damping, which removes speed linearly and never reverses it.
4. Turbulence: a curl-noise direction sampled at the particle's position,
   scrolled by `speed`. `influence` steers the velocity towards it, keeping its
   speed, at a rate independent of the frame rate, and `strength` pushes along
   it as an acceleration, which is what moves a slow smoke particle at all.
5. Controlled velocity, which is not accumulated: radial velocity and orbit
   velocity around the emitter's Y axis.
6. Movement, then collision along the segment moved.
7. Spin from angular velocity, then the display values: size from `draw.size`
   times scale, angle, colour from `color`, the initial colour ramp picked once
   by seed, the colour ramp over life, the alpha curve and the hue rotation.

With `local_coords` the whole simulation runs in the emitter's space, gravity
included, and the emitter's transform is applied when the frame is built.

## Collision

`Scene::advance_particles` gathers every active voxel grid into a
`GridParticleCollider`, which sweeps each particle's movement segment through
the grids it overlaps with a voxel DDA in grid space. A hit reports the face
crossed, so the normal is exact on rotated and scaled grids. Solid means what
physics means by it, `material_is_solid`, so unphysical voxels do not stop
particles either.

`Rigid` places the particle on the face, offset by half its size when
`use_scale` is set, removes the velocity into the face, scales what is left by
`1 - friction` and reflects `bounce` of the normal speed, in world space even
when the effect simulates in local coordinates. A contact slower than 0.05 m/s
into the face is a particle resting on it: it is resolved the same way, but it
is not counted as a collision and does not fire an `AtCollision` sub emitter,
so settled debris does not spray every step. `HideOnContact` kills the
particle. A particle that starts inside a solid voxel is pushed back the way
it came.

## Gas

An effect with `gas` enabled behaves like a gas rather than a spray. Each step,
before the particles move, a spatial hash of the emitter's live particles finds
every pair closer than `spacing` times their mean size; each pushes the other
away in proportion to the overlap, up to `pressure` m/s², and the two blend
their velocities by `viscosity`, which keeps the cloud from jittering. With
buoyancy from an upward `gravity`, some damping and `Rigid` collision, smoke
released in a closed voxel room rises, spreads under the ceiling and fills the
room downwards; break a hole in the roof and the pressure pushes it out, since
collision is against the grids as they are that step. Every emitter steps in
the same sub-steps and one hash holds the gas of all of them, in world space, so
smoke from two emitters crowds the same room rather than passing through itself.

Moving voxel bodies stir gas. `Scene::advance_particles` hands each active body
moving faster than 0.05 m/s to the simulation as a `ParticleMover`, an oriented
box with its linear and angular velocity. Gas near the box is dragged towards
the velocity of its surface, scaled by the effect's `stir`, and gas inside it is
pushed out, so a crate thrown through smoke parts it and leaves a swirling wake.

## Sub emitters

A sub emitter names another `.particles` effect. `AtEnd` emits `amount`
particles of it where a particle dies of age, `AtCollision` where it hits a
voxel, and `Constant` every `1 / frequency` seconds along its path.
`keep_velocity` adds the parent's velocity. Sub particles are always simulated
in world space, and a sub effect's own sub emitter is not followed, so an effect
cannot recurse into itself.

## Lights and debris

An effect with its `light` enabled lights the scene: each emitter becomes one
point light at the weighted centre of its live particles, fading with them and
flickering if asked, which is what makes a fire light the room around it.

Debris is the game's to decide. `Scene::voxel_breaks()` reports every voxel
destruction broke in a step, with its position, velocity, material and colour,
and `ParticleEmitter::emit` spawns one particle at a point in a given colour, so
a behaviour can turn broken wood into splinters and broken concrete into dust.
The engine emits nothing on its own.

## Where it runs in the frame

`SceneRuntime::update` advances particles after the behaviours' `update`, so a
behaviour's `restart()` or `burst()` shows in the same frame, and before the
user interface and the structural boundary. The simulation writes no entity,
transform or body, so it adds no ordering constraint to the frame described in
[Architecture](architecture.md). `App::plays_particles` switches it off, which
the editor does not: particles preview live in the Scene panel, as they do in
Godot's viewport, because nothing they do can change the document.

## Rendering

`build_render_frame` copies each active emitter's live particles into
`RenderFrame::particles`, in world space, with one `RenderParticleStyle` per
effect. The renderer then:

1. **Sorts** all particles back to front by distance to the camera, keeping the
   nearest `particle_render_limit`, and packs them with their styles.
2. **Builds the density volume** on the CPU. Every particle of a volumetric
   effect that self-shadows or casts shadows splats `alpha * density` into a grid of at most
   `particle_volume_max_dim` cells per axis fitted around them all.
3. **Lights each particle once**, in `particle_light.comp.hlsl`: the ambient
   term plus every light, each shadowed by one ray through the world volume
   towards the light's centre and, for volumetric effects, by the transmittance
   of the density volume along the same direction. The result is stored as an
   order-1 spherical harmonic per colour channel. Ambient light is attenuated by
   the density above the particle.
4. **Draws camera-facing quads** from the sorted buffer into an `RGBA16F`
   particle target, depth tested against the primary pass's depth without
   writing it, in its own rendering scope after the denoiser. Colour is
   premultiplied; alpha is transmittance. Alpha blending covers colour and
   dims what lies behind, additive blending writes an alpha of zero, so both
   modes share one sorted stream and one pipeline.
5. **Composites** before exposure and tone mapping:
   `scene * particles.a + particles.rgb`, so particles are HDR and take the same
   exposure and ACES curve as the world.

A fragment derives a sphere normal from its position on the quad, which is what
makes a flat billboard shade like a puff, and evaluates the harmonic with it.
Volumetric shading adds light arriving from behind the particle, which is what
lights the rim of a plume against the sun. Soft particles fade within
`soft_distance` of the G-buffer surface behind them.

| Sprite | Shape |
| --- | --- |
| `soft` | A disc with a smooth falloff |
| `disc` | A hard-edged, antialiased disc |
| `smoke` | A soft disc eroded by animated value-noise, seeded per particle |
| `cube` | A voxel cube, ray traced in the fragment shader and spun about a per-particle axis |

| Billboard | Orientation |
| --- | --- |
| `camera` | Faces the camera, rotated by the particle's angle |
| `velocity` | Stretched along the screen-space velocity by `velocity_stretch`, for sparks and rain |
| `horizontal` | Lies flat in the XZ plane, for ripples and ground decals |

Volumetric effects with `cast_shadows` set shadow the world through the same
density volume: shadow rays from every surface are multiplied by the smoke's
transmittance towards the light, ambient occlusion rays count it as partial
occlusion, and [fog](rendering.md#fog-passes) light shafts are cut off where
the smoke is thick. Other particles cast no shadows, and no particle is
reflected. There is no texture or flipbook support: the sprites
are procedural, which is what keeps the pass to one pipeline with no samplers.

## Authoring

The editor's Particle Effect panel edits a `.particles` asset in the groups
Godot's inspector uses: Time, Emission shape, Direction and velocity, Animated
velocity, Accelerations, Display, Turbulence, Collision, Sub emitter and Draw.
Each randomised parameter is a minimum and maximum with a curve editor behind
its `~` button; colour ramps use a gradient editor. Edits reach every emitter
using the effect in the viewport as they are made, before saving. The
inspector's Restart and Burst buttons replay an emitter, and the gizmo draws the
emission shape, the direction and spread, and the bounds of the live particles.

From the command line, `voxel particles new|show|set` creates, prints and edits
an effect by key path, and `voxel entity create --asset <effect>` places an
emitter. See [CLI](cli.md).
