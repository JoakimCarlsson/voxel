# Particle effects

```rust
use voxel_engine::document::{ParticleEffect, read_particle_text, write_particle_text, validate_particle};
```

A particle effect is a `.particles` asset: UTF-8 JSON with a `.meta` sidecar,
written by the same writer as `.anim` and `.audio`. It holds the particle
process settings together with the settings that shape an
emission cycle and the draw settings. `PARTICLE_FORMAT_VERSION` is 1,
and a file naming another version, or another `format`, is rejected rather
than migrated. The behaviour it describes is in [Particles](../../particles.md).

```rust
pub struct ParticleEffect {
    pub id: Guid,
    pub amount: u32,
    pub lifetime: f32,
    pub one_shot: bool,
    pub preprocess: f32,
    pub explosiveness: f32,
    pub randomness: f32,
    pub lifetime_randomness: f32,
    pub local_coords: bool,
    pub emission: Emission,
    pub direction: Vec3,
    pub spread_degrees: f32,
    pub flatness: f32,
    pub inherit_velocity: f32,
    pub gravity: Vec3,
    pub wind_influence: f32,
    pub parameters: [Parameter; PARAMETER_COUNT],
    pub color: Color,
    pub color_ramp: Gradient,
    pub color_initial_ramp: Gradient,
    pub alpha_curve: Curve,
    pub turbulence: Turbulence,
    pub collision: Collision,
    pub gas: Gas,
    pub sub_emitter: SubEmitter,
    pub draw: Draw,
    pub field: Field,
    pub light: Light,
}
```

`ParticleEffect` lives in `voxel_document`; its sampling and simulation are in
`voxel_particles`. `id` comes from the sidecar, not the file. `Default` gives 16
particles, a one-second lifetime, direction up, a 45 degree spread, gravity of
-9.8 m/s² and the two parameters that are not zero: `Scale` and
`InitialVelocity` are both 1. `voxel_particles::parameter(&effect, id)` and
`parameter_mut` index `parameters` by `ParameterId`.

## Time

| Field | Meaning |
| --- | --- |
| `amount` | The pool size, 1 to `MAX_AMOUNT` (65536) |
| `lifetime` | Seconds per emission cycle, and the longest a particle lives |
| `one_shot` | Emit one cycle, then stop |
| `preprocess` | Seconds simulated when the emitter restarts |
| `explosiveness` | 0 spreads spawns over the cycle, 1 emits them all at once |
| `randomness` | Jitter of each slot's spawn time, 0 to 1 |
| `lifetime_randomness` | Shortens each particle's life by up to this fraction |
| `local_coords` | Simulate in the emitter's space, so particles move with it |

## Emission and direction

```rust
pub struct Emission {
    pub shape: EmissionShape,
    pub offset: Vec3,
    pub sphere_radius: f32,
    pub box_extents: Vec3,
    pub ring_axis: Vec3,
    pub ring_radius: f32,
    pub ring_inner_radius: f32,
    pub ring_height: f32,
}
```

Defaults are a `Point` shape, radii of 1, extents of 1, a `ring_axis` up and no
inner radius or height. `EmissionShape` is `Point`, `Sphere` (a uniform volume),
`SphereSurface`, `Box` (half extents) or `Ring` (an annulus about `ring_axis`,
area-uniform between the two radii, `ring_height` thick). Positions are in the
emitter's space and take its scale.

A particle leaves along `direction`, rotated by up to `spread_degrees` (a half
angle, 0 to 180) and flattened into a fan by `flatness`. `inherit_velocity` adds that fraction
of the emitter's own velocity.

## Parameters

```rust
pub struct Parameter {
    pub minimum: f32,
    pub maximum: f32,
    pub curve: Curve,
}
```

Each particle picks one value in `[minimum, maximum]` from its seed and
multiplies it by `curve` at its life fraction.

| `voxel_particles::ParameterId` | Key | Unit |
| --- | --- | --- |
| `InitialVelocity` | `initial_velocity` | m/s along the spread direction. The curve is not used. |
| `AngularVelocity` | `angular_velocity` | Degrees per second of billboard spin |
| `OrbitVelocity` | `orbit_velocity` | Turns per second about the emitter's Y axis |
| `RadialVelocity` | `radial_velocity` | m/s away from the emission origin |
| `LinearAcceleration` | `linear_acceleration` | m/s² along the velocity |
| `RadialAcceleration` | `radial_acceleration` | m/s² away from the emission origin |
| `TangentialAcceleration` | `tangential_acceleration` | m/s² around the emitter's Y axis |
| `Damping` | `damping` | m/s² of speed removed |
| `Angle` | `angle` | Degrees of initial billboard rotation |
| `Scale` | `scale` | Multiplier of `draw.size` |
| `HueVariation` | `hue_variation` | Turns of hue rotation, -1 to 1 |
| `TurbulenceInfluence` | `turbulence_influence` | 0 to 1, how hard turbulence steers |

`ParameterId::key`, `label` and `from_key` map between the enum, the file key
and the label the editor shows; `ParameterId::ALL` lists them in index order.

## Curves and gradients

```rust
pub struct CurvePoint { pub offset: f32, pub value: f32 }
pub struct Curve {
    pub interpolation: CurveInterpolation,
    pub points: Vec<CurvePoint>,
}

pub struct ParticleColor { pub color: Color, pub alpha: f32 }
pub struct GradientStop { pub offset: f32, pub value: ParticleColor }
pub struct Gradient { pub stops: Vec<GradientStop> }

pub fn sample_curve(curve: &Curve, offset: f32) -> f32;
pub fn sample_gradient(gradient: &Gradient, offset: f32) -> ParticleColor;
pub fn sort_curve(curve: &mut Curve);
pub fn sort_gradient(gradient: &mut Gradient);
```

The sampling and sorting functions are in `voxel_particles`.

Offsets run over a particle's life, 0 to 1. An empty curve samples as 1 and an
empty gradient as opaque white, so neither changes anything until it has a
point. Outside the first and last point the end value holds. `CurveInterpolation::Smooth`
interpolation eases each segment with a smoothstep, which never overshoots the
points. A curve holds at most `CURVE_MAX_POINTS` points and a gradient
`GRADIENT_MAX_STOPS` stops; the reader sorts both.

`color` multiplies the stop picked from `color_initial_ramp` once per particle
and the stop of `color_ramp` at its age, and `alpha_curve` multiplies the alpha.

## Turbulence, collision and sub emitters

```rust
pub struct Turbulence {
    pub enabled: bool,
    pub strength: f32,
    pub scale: f32,
    pub speed: Vec3,
    pub speed_random: f32,
}

pub struct Collision {
    pub mode: CollisionMode,
    pub friction: f32,
    pub bounce: f32,
    pub use_scale: bool,
}

pub struct SubEmitter {
    pub mode: SubEmitterMode,
    pub effect: AssetReference,
    pub frequency: f32,
    pub amount: u32,
    pub keep_velocity: bool,
}
```

Defaults: turbulence strength 1, scale 4, speed `(0, 0.5, 0)` and speed random
0.2; sub emitter frequency 4 and amount 1, mode and collision disabled.

Turbulence samples curl noise whose features are `scale` metres across,
scrolled at `speed` metres per second, varied per particle by `speed_random`.
`CollisionMode` is `Disabled`, `Rigid` or `HideOnContact`, and
`SubEmitterMode` is `Disabled`, `Constant`, `AtEnd` or `AtCollision`.

An effect whose collision is not `Disabled` stays on its side of the voxels in
two more ways. A particle whose place in the emission shape lies behind a
voxel, seen from the emitter, is born just in front of that voxel instead, so
an effect started at a wall does not seed the room behind it. And its sprites
are cut off wherever a voxel lies between a point of the sprite and the middle
of the particle, so a large puff that a wall stopped does not show through
the wall.

## Wind

`wind_influence` (0 to 1, default 0, `"wind_influence"` in the file) is how much
of the scene's [wind](weather.md) pushes the effect's particles. Each step
their horizontal velocity moves towards the wind's, at a rate of
`wind_influence * 2` per second, so 1 lets a particle take on the wind's speed
within about half a second and 0 ignores it. The wind's vertical component
accelerates them by the same rate, so a flat wind never fights gravity or the
buoyancy of smoke. With `local_coords` the wind is rotated into the emitter's
space. Sub emitter particles, which simulate in world space, take the wind as it
is. Wind is scene state set by the game, so an effect previewed in the editor,
which sets none, is unaffected.

## Draw

```rust
pub struct Draw {
    pub sprite: Sprite,
    pub billboard: Billboard,
    pub shading: Shading,
    pub blend: Blend,
    pub layer: Layer,
    pub size: f32,
    pub energy: f32,
    pub emission: f32,
    pub velocity_stretch: f32,
    pub soft_distance: f32,
    pub density: f32,
    pub ambient_share: f32,
    pub scatter_anisotropy: f32,
    pub scatter_floor: f32,
    pub self_shadow: bool,
    pub receive_shadows: bool,
    pub cast_shadows: bool,
}
```

Defaults: `Soft`, `Camera`, `Unlit`, `Alpha`, `Scene`, size 0.25, energy 1,
soft distance 0.25, density 4, ambient share 0.6, anisotropy 0.7, floor 0.1 and
all three shadow flags on.

| Field | Meaning |
| --- | --- |
| `sprite` | `Soft`, `Disc`, `Smoke`, `Cube`, `Streak` (a quad tapering to a tail, for rain and sparks), `Ring` (a thin ring, for ripples) or `Flame` (fire: see below) |
| `billboard` | `Camera`, `Velocity` or `Horizontal` |
| `shading` | `Unlit` draws the colour as radiance; `Lit` lights it; `Volumetric` lights it as a scattering puff; `Analytic` lights it without any ray, from a share of the ambient light and a forward-scattering lobe of every light, cheap enough for a hundred thousand particles |
| `layer` | `Scene` draws before temporal antialiasing; `Sharp` draws after it into a layer the tone map composes, so fast thin particles do not smear or ghost |
| `blend` | `Alpha` covers what is behind; `Additive` only adds light |
| `size` | Metres across at a scale of 1 |
| `energy` | Multiplies the final radiance, which is how an unlit spark glows past white |
| `emission` | Self-lit colour added to lit and volumetric shading |
| `velocity_stretch` | Seconds of motion a `Velocity` billboard is stretched over |
| `soft_distance` | Metres over which a particle fades into the surface behind it |
| `density` | Optical density per unit alpha, for volumetric self-shadowing |
| `ambient_share` | `Analytic` shading: the share of the ambient light a particle receives, 0 or more |
| `scatter_anisotropy` | `Analytic` shading: the Henyey-Greenstein asymmetry of the lobe, 0 to 0.99. High values light a particle only when the light is behind it, as rain is |
| `scatter_floor` | `Analytic` shading: light scattered in every direction, added to the lobe, 0 or more |
| `self_shadow` | Volumetric particles shadow one another through the density volume |
| `receive_shadows` | Lit and volumetric particles are shadowed by voxel grids |
| `cast_shadows` | Volumetric particles shadow and occlude the world, and cut off light through fog |

A `Flame` sprite draws fire by its heat and takes no light. The brightness of
the particle's colour is its temperature, from 1, white hot, through yellow,
orange and red to 0, black soot, so a colour ramp from white to black makes a
flame that cools into smoke; hue, `shading` and `emission` are not used. The
edge of the sprite is torn by noise, further as the alpha falls, and a broader
noise makes hot veins and sooty patches. Both noises are laid in the world and
not on the sprite, so the overlapping sprites of one fire share their folds
and read as one body. Use `blend: alpha`: the sprites then cover one another
and keep their detail, where additive ones would add up to a flat glow.

## Field

```rust
pub struct Field {
    pub enabled: bool,
    pub extents: Vec3,
    pub density: f32,
    pub velocity: Vec3,
    pub speed_random: f32,
    pub size_random: f32,
    pub sway: Vec3,
    pub sway_frequency: f32,
    pub twinkle: f32,
    pub twinkle_rate: f32,
    pub alpha: f32,
    pub edge_fade: f32,
    pub near_fade_start: f32,
    pub near_fade_end: f32,
    pub minimum_pixels: f32,
    pub cover: FieldCover,
    pub impact_ratio: f32,
}
```

Defaults: extents `(40, 32, 40)`, density 1, velocity `(0, -9, 0)`, speed random
0.15, sway frequency 1, twinkle rate 1, alpha 1, edge fade 0.3, near fade 0.3 to
1.2, minimum pixels 1.4, `FieldCover::Stop` and impact ratio 0.1.

With `enabled`, the effect is a stateless field instead of a simulation: its
particles are placed by a closed form of their index and the emitter's clock in the
vertex shader, inside a box centred on the emitter that wraps around it, so a box
that follows the camera never runs out. `amount`, `lifetime`, `emission`,
`direction`, `spread_degrees`, `gravity`, the parameters other than `Scale`, `turbulence`,
`collision`, `gas` and `light` are ignored. `color`, `color_initial_ramp`,
`wind_influence`, `draw` and the sub emitter are used. The design is in
[Particles](../../particles.md#field-effects).

| Field | Meaning |
| --- | --- |
| `extents` | Size of the box in metres, each axis 1 to `FIELD_MAX_EXTENT` (256) |
| `density` | Particles per cubic metre at an amount ratio of 1, up to `FIELD_MAX_DENSITY` (1024). The count is `density * volume`, at most `FIELD_MAX_COUNT` (262144) |
| `velocity` | Metres per second of a particle at a speed factor of 1, under 200 |
| `speed_random` | Each particle's speed factor is 1 plus or minus this fraction, 0 to 1 |
| `size_random` | Each particle's size varies by this fraction, 0 to 1 |
| `sway`, `sway_frequency` | Amplitude in metres on each axis and rate in hertz of a wobble with a phase per particle |
| `twinkle`, `twinkle_rate` | How deeply, 0 to 1, and how fast in hertz each particle fades in and out, out of phase with the others |
| `alpha` | Opacity of a particle, 0 to 1. Colours come from `color`, a colour per particle from `color_initial_ramp`, and the emitter's tint |
| `edge_fade` | The fraction of the box, from its edge inwards, over which particles fade out, 0 to 1 |
| `near_fade_start`, `near_fade_end` | Metres from the camera over which a particle fades in; the end is not before the start |
| `minimum_pixels` | Width in pixels below which a particle is drawn this wide and faded by the difference |
| `cover` | `Stop` culls a particle where it meets the highest solid voxel of its column, in the [cover map](weather.md#cover-map); `Ignore` does not |
| `impact_ratio` | The share of the particles that also splash, 0 to 1. Needs `cover: Stop` and a sub emitter fired `AtCollision`; the collision mode is not needed |

For a field effect, a sub emitter set to `AtCollision` is drawn as impacts: the
sub effect's `lifetime`, `draw`, `color`, `color_ramp`, `alpha_curve` and `Scale`
parameter give the look of a splash over its life, baked at eight samples. The
count is `impact_count(field, drops)`, `impact_ratio` of the drawn
particles, at most `IMPACT_MAX_COUNT` (65536). `field_count(field,
amount_ratio)` is the number of particles drawn.

```rust
pub fn field_count(field: &Field, amount_ratio: f32) -> u32;
pub fn impact_count(field: &Field, drops: u32) -> u32;
```

Both are in `voxel_particles`; the impact baking uses `IMPACT_SAMPLES` (8).

## Gas

```rust
pub struct Gas {
    pub enabled: bool,
    pub spacing: f32,
    pub pressure: f32,
    pub viscosity: f32,
    pub stir: f32,
}
```

Defaults: spacing 0.8, pressure 1.5, viscosity 0.5 and stir 1.

A gas effect's particles push apart when they come closer than `spacing` times
their mean size, with an acceleration of up to `pressure` m/s², and blend their
velocities towards their neighbours' by `viscosity`. Together with an upward
`gravity` and `Rigid` collision this is what makes smoke fill a room from the
ceiling down and leave through any opening. Gas from different emitters pushes
together, so two plumes crowd one room rather than passing through each other.
`stir`, 0 to 1, is how strongly a moving body drags the gas along with it; at 0
bodies pass through the gas and neither drag it nor push it out of their way.
See `ParticleMover` in [ParticleWorld](particles.md).

## Light

```rust
pub struct Light {
    pub enabled: bool,
    pub color: Color,
    pub energy: f32,
    pub range: f32,
    pub size: f32,
    pub flicker: f32,
    pub shadow: bool,
}
```

Defaults: colour `(1, 0.6, 0.3)`, energy 2, range 4, size 0.1 and shadows on.

An enabled light makes each emitter of the effect one point light, placed at
the alpha-weighted centre of its live particles, so it follows a fire as it
leans and gutters. `energy` is reached once the live particles' alpha adds up to
half of `amount`, and scales down below that, so a light fades in and out with
its effect. `flicker`, 0 to 1, modulates the energy with a few summed sines of
the emitter's time. `size` is the light's source radius and `shadow` whether it
casts shadows, as on a [point light](light.md). Particle lights count against
the scene's lights like any other.

## Files

```rust
pub fn write_particle_text(effect: &ParticleEffect) -> String;
pub fn read_particle_text(source: &str) -> Result<ParticleEffect, String>;
pub fn validate_particle(effect: &ParticleEffect) -> Vec<String>;
```

The file writes every field, empty curves included, so every key can be set
by path. A field missing from a file takes its default, so
a hand-written effect may name only what it changes. Enumerations are written as
their lower-case keys, `sphere_surface` or `hide_on_contact`, and an unknown key
is rejected with a message naming it rather than read as a default. The
`from_key` functions return `None` for the same case. A curve point
is a `[offset, value]` pair, and a negative or oversized amount is clamped to
zero or one past its limit so that validation reports it.

```json
{
  "format": "voxel.particles",
  "format_version": 1,
  "amount": 90,
  "lifetime": 7.0,
  "emission": {"shape": "sphere", "sphere_radius": 0.35},
  "gravity": [0, 0.25, 0],
  "parameters": {
    "scale": {"minimum": 0.8, "maximum": 1.2,
              "curve": {"interpolation": "smooth", "points": [[0, 0.35], [1, 2.2]]}}
  },
  "alpha_curve": {"points": [[0, 0], [0.12, 0.85], [1, 0]]},
  "draw": {"sprite": "smoke", "shading": "volumetric", "size": 1.4}
}
```

`read_particle_text` leaves `id` unset. `AssetLibrary::particle_effect` and
`particle_effect_of` load the file, set `id` from the sidecar and cache it.
Saving is `write_particle_text` through `replace_file` with a backup directory,
then `ensure_asset_meta` for the sidecar.
A file made before the `field` group and the newer `draw` keys is read as it
always was: they are optional and default to a simulated, scene layer, unlit
effect, so the format version is unchanged. `validate_particle` reports
field extents, density and velocity out of range, fractions outside `[0, 1]`,
a near fade that ends before it starts and an out-of-range scatter
anisotropy, and an empty or oversized pool, a non-positive
lifetime, fractions outside `[0, 1]`, a parameter whose maximum is below its
minimum, curve points and gradient stops outside the lifetime, negative sizes,
a sub emitter amount outside `[1, SUB_EMITTER_MAX_AMOUNT]`, a sub emitter with
no effect, one naming the effect itself, and one that fires on
collision while collision is disabled.
