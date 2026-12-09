# Particles

Particle effects are a fixed
pool of particles, one emission cycle per lifetime, randomised parameters with
optional curves over each particle's life, and a fixed order of operations
each step. The simulation is on the CPU, in the headless crate
`voxel_particles`, so it is deterministic, runs without a device, and collides
with voxel grids exactly. Only lighting and drawing reach the GPU.

For streams too dense to simulate, an effect can instead be a **field**: a box of
particles whose motion is a closed-form function of the particle index and the
time, evaluated in the vertex shader. Rain, snow, blowing dust, ash, falling
leaves, pollen and fireflies are all fields; see [Field effects](#field-effects).

The public types are in [ParticleWorld](api/scene/particles.md),
[particle effects](api/scene/particle-effect.md) and
[scene particles](api/scene/scene-particles.md).

## Effects, emitters and particles

An effect is a `.particles` asset: the process settings plus the timing and
draw settings. It is JSON with a `.meta` sidecar, loaded through
`AssetLibrary::particle_effect` into a `voxel_document::ParticleEffect`, and
shared: `voxel_stage::particles::effect_handle` loads it into the scene's
`ParticleWorld` once, keyed by the asset `Guid`, however many emitters use it.

An emitter is the `voxel.particle_emitter` component. It names an effect and carries what varies per
placement: `emitting`, `speed_scale`, `amount_ratio`, `tint` and `seed`. Its transform
is the entity's, delivered through the same consumer path as a light's, so a
parented or physics-driven emitter moves with its body and a rigid body's
interpolated pose is what particles spawn from.

Each emitter owns a pool of `amount` particles and, when its effect has a sub
emitter, a second pool sized by the sub effect's `amount`.

## Emission timing

Emission is phase-driven. The emitter's phase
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
`PREPROCESS_STEP_SECONDS` (1/30 s), the moment an emitter restarts, so a torch
is already burning when a scene opens. `amount_ratio` culls a fraction of spawns
without resizing the pool, and `burst(count)` fills free slots immediately,
outside the cycle, for impacts a game triggers.

A frame is simulated in sub-steps of at most `MAX_STEP_SECONDS` (1/60
s), scaled by the emitter's `speed_scale`. A seed of zero draws a new seed from
the emitter's handle and restart count; any other seed replays the same effect
exactly.

## Per-particle randomness

A particle stores its seed, not its random values. Every randomised parameter
is `lerp(minimum, maximum, rand(seed, parameter))` multiplied by the parameter's
curve sampled at `age / lifetime`, recomputed each step, which is why a curve edited live changes particles already in flight. The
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
`GridCollider`, which sweeps each particle's movement segment through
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

Collision and stirring cost what is near a particle, not the scene. The grids
are sorted into blocks of 3.2 m the first time a particle is swept in a step,
into one table of buckets the blocks are hashed into, counted and then filled,
so sorting thousands of grids allocates three lists; a sweep looks at the
grids listed for the blocks its segment crosses and tells the ones that do not
reach it by their bounds. The movers that stir gas are sorted into blocks of
4 m by how far they reach, laid out over the space the gas bodies are in and
two blocks around it; a mover that reaches none of them, a fragment far from
any smoke, is left out. Both find what trying every grid and every mover in
turn finds, so smoke, sparks and embers can collide in a scene of thousands of
pieces of debris. The crumbs themselves, the bodies the physics flags as
debris, are left out of both: thousands of them are in the air after a blast,
each a few cells across, and neither what one does to a puff of smoke nor a
spark that lands on one is seen (`Stage::particle_movers`).

A body's pressure and its stirring depend on the gas and the movers as they
stood before the step and on nothing another body gets, so from 384 gas
bodies on the solver spreads both passes over up to eight threads, blocks of 32
bodies handed out as threads come free, and ends bit for bit where it ends on
one. The threads are a `voxel_tasks::Pool` the solver starts the first time it
has that many bodies and keeps, so a step wakes them instead of starting them.
The pressure pass reads the bodies from lists sorted by hash cell, one
list per number, eight bodies at a time, and adds up what each gives in the
order the bodies were gathered.

Moving voxel bodies stir gas. `Scene::advance_particles` hands each active body
moving faster than 0.05 m/s to the simulation as a `ParticleMover`, an oriented
box with its linear and angular velocity. Gas near the box is dragged towards
the velocity of its surface, scaled by the effect's `stir`, and gas inside it is
pushed out, so a crate thrown through smoke parts it and leaves a swirling wake.
A gas whose `stir` is 0 is left alone: bodies pass through it, which is what
keeps the smoke of an explosion from being carried to the ground by the debris
that falls through it.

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
and `Emitter::emit(ParticleSpawn)` spawns one particle at a point in a given colour, so
a behaviour can turn broken wood into splinters and broken concrete into dust.
The engine emits nothing on its own.

## Where it runs in the frame

`Runtime::update` advances particles after the behaviours' `update`, so a
behaviour's `restart()` or `burst()` shows in the same frame, and before the
user interface and the structural boundary. The simulation writes no entity,
transform or body, so it adds no ordering constraint to the frame described in
[Architecture](architecture.md). `App::plays_particles` switches it off, which
the editor does not: particles preview live in the Scene panel, because nothing they do can change the document.

## Rendering

`Scene::render_frame` copies each active emitter's live particles into
`RenderFrame::particles`, in world space, with one `ParticleStyle` per
effect. The renderer then:

1. **Sorts** all particles back to front by distance to the camera, keeping the
   nearest `RENDER_LIMIT` (131072), and packs them with their styles.
2. **Builds the density volume** on the CPU. Every particle of a volumetric
   effect that self-shadows or casts shadows splats `alpha * density` into a grid of at most
   64 cells per axis around them all. Its cells lie on a lattice fixed in the
   world: the cell size is 5 cm doubled until the smoke fits, and the corner is
   a multiple of it, so the smoke is sampled the same way from frame to frame
   and its shadows hold still while it drifts. A particle smaller than three
   cells across is spread over three, thinned to dim a ray as much as before.
3. **Lights each particle once**, in `particle_light.wgsl`: the ambient
   term, as far as the sky's light reaches the particle (see the
   [sky light volume](rendering.md#sky-light-volume)),
   plus every light, each shadowed by one ray through the world volume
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
| `streak` | A quad that tapers to a point at its tail, for rain and sparks; pair it with the `velocity` billboard |
| `ring` | A thin soft ring, for ripples; pair it with the `horizontal` billboard |

| Billboard | Orientation |
| --- | --- |
| `camera` | Faces the camera, rotated by the particle's angle |
| `velocity` | Stretched along the screen-space velocity by `velocity_stretch`, for sparks and rain |
| `horizontal` | Lies flat in the XZ plane, for ripples and ground decals |

| Shading | Lighting |
| --- | --- |
| `unlit` | The colour as it is |
| `lit` | A spherical harmonic per particle: ambient plus every light, each shadowed by a ray |
| `volumetric` | `lit`, plus light from behind, self shadowing and shadows cast |
| `analytic` | No rays: a share of the ambient light, as far as the sky's light reaches the particle, plus, from every light that reaches the particle, a forward-scattering lobe. Shadows do not reach it. It is what a hundred thousand particles can afford, and it lights streaks against the sun and in a lamp's cone |

Field particles support `unlit` and `analytic`; `lit` and `volumetric` draw as `analytic`.

A `draw.layer` of `sharp` draws the effect after temporal antialiasing, into a
layer the tone map composes under the scene exposure, so fast, thin particles
do not smear or ghost with the camera; `scene`, the default, draws before it,
with the particles that take part in antialiasing. Sharp particles are not
blended into fog and cannot be reflected, and are drawn over the scene's
volumetric fog and clouds.

Volumetric effects with `cast_shadows` set shadow the world through the same
density volume: shadow rays from every surface are multiplied by the smoke's
transmittance towards the light, ambient rays bring less through it,
and [fog](rendering.md#fog-passes) light shafts are cut off where
the smoke is thick. Other particles cast no shadows, and no particle is
reflected. There is no texture or flipbook support: the sprites
are procedural, which is what keeps the pass to one pipeline with no samplers.

## Field effects

An effect with `field.enabled` does not simulate. Its particles exist only in the
vertex shader: particle *i* of an emitter is at

```text
place(i, t) = hash(i) * extents + speed(i) * travel + drift + sway(i, t)   wrapped into the box
```

where `travel` is the integral of `field.velocity`, `drift` the integral of the
wind times `wind_influence`, and `sway` a small sinusoid with a phase drawn from
the hash. The emitter keeps only those three integrals and its clock
(`Emitter::field_state`), integrated each step in `ParticleWorld::advance`
and wrapped so they never lose precision: the state is a few floats, whatever
the count. The box is `extents` metres across and centred on the emitter's
transform, and the particles repeat with a period of the box in every axis, so a
box parented to the camera, or moved to it by a game every frame, follows it
while the particles stay where they are in the world. Particles fade out towards
the box edge (`edge_fade`) and close to the camera (`near_fade_*`).

The count is `density * volume(extents)` particles per cubic metre, scaled by the
emitter's `amount_ratio`, and at most `FIELD_MAX_COUNT` (262144) per
emitter. The ratio is the intensity knob a game turns: it draws the first *n* of
particles that are uniformly placed, so lowering it thins the field evenly and a
change is continuous. Because nothing is simulated, nothing is sorted, copied or
uploaded per particle: a field costs the vertex and fragment work of what it
draws and no CPU time that grows with its count.

| Setting | Meaning |
| --- | --- |
| `velocity`, `speed_random` | Metres per second. Each particle's speed is scaled by up to `speed_random` either way, quantised so the travel can wrap without a seam |
| `wind_influence` | The share of `Weather::wind` the particles drift with, the effect's ordinary setting |
| `sway`, `sway_frequency` | The amplitude in metres on each axis and the rate in hertz of a per-particle wobble: snow, leaves, pollen, fireflies |
| `size_random` | Each particle's size varies by this fraction of `draw.size` |
| `twinkle`, `twinkle_rate` | Fades each particle in and out, out of phase, at this rate: fireflies |
| `alpha` | Opacity of a particle at full strength |
| `color`, `color_initial_ramp` | Colour, times a colour picked per particle from the initial ramp, sampled at 16 points, times the emitter's `tint`. Leaves pick from green to brown this way |
| `minimum_pixels` | A particle thinner than this is drawn this wide and faded by the difference, so distant rain shimmers instead of vanishing |
| `cover` | `stop` culls a particle where it meets the highest solid voxel of its column, so it never falls through a roof or shows indoors. `ignore` leaves it alone |
| `impact_ratio` | With `cover: stop` and a sub emitter that fires at collision, the share of the particles that also splash |

The `draw` group applies as it does to any effect: `streak` with the `velocity`
billboard and `velocity_stretch` makes rain, a `disc` makes snow, `additive`
blend and `unlit` make fireflies, `analytic` shading lights the lot, and `sharp`
keeps it crisp. Time, emission, velocity, acceleration, turbulence, collision,
gas and light settings are ignored in field mode.

### Impacts

Set the sub emitter of a field effect to fire `at_collision` and name an ordinary
effect: it becomes what happens where a particle lands. Its `lifetime`, `draw`
(a `ring` sprite on the `horizontal` billboard is a ripple), `color`, `color_ramp`,
`alpha_curve` and `scale` parameter with its curve describe the splash over its
life. Nothing is read back from the GPU. Each splash is an independent
periodic event of the field's clock, at a fresh random column of the box each
cycle, on the highest solid voxel of that column from the
[cover map](api/scene/weather.md#cover-map), and so on ground and roofs and never
under one. There are `impact_ratio` times as many candidates as particles. The
analytic maths is mirrored on the CPU in `voxel_particles::field`.

### Driving a field from a game

The engine knows no weather. A game places an emitter with a field effect in the
scene, moves it to the camera each frame (or parents it to the camera) and sets
`Emitter::set_amount_ratio` and `set_tint` from whatever its weather
means. A dust storm is a new `.particles` file:

```sh
voxel particles new effects/sandstorm.particles
voxel particles set effects/sandstorm.particles field.enabled=true \
    field.density=4 field.extents=30,12,30 field.velocity=0,-0.2,0 \
    wind_influence=1.4 color=0.85,0.65,0.4 draw.size=0.05 draw.shading=analytic
```

plus one `set_amount_ratio` call on the emitter. Fireflies, falling ash, pollen and embers are
the same file with different numbers.

## Authoring

The editor's Particle Effect panel edits a `.particles` asset in these groups:
Time, Emission shape, Direction and velocity, Animated
velocity, Accelerations, Display, Turbulence, Collision, Sub emitter and Draw,
and above them a Field group that switches to field mode and replaces the
groups that describe a simulation.
Each randomised parameter is a minimum and maximum with a curve editor behind
its `~` button; colour ramps use a gradient editor. Edits reach every emitter
using the effect in the viewport as they are made, before saving. The
inspector's Restart and Burst buttons replay an emitter, and the gizmo draws the
emission shape, the direction and spread, and the bounds of the live particles.

From the command line, `voxel particles new|show|set` creates, prints and edits
an effect by key path, and `voxel entity create --asset <effect>` places an
emitter. See [CLI](cli.md).
