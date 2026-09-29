# Particle effects

```cpp
#include <voxel/particle_effect.hpp>
```

A particle effect is a `.particles` asset: UTF-8 JSON with a `.meta` sidecar,
written by the same writer as `.anim` and `.audio`. It is the counterpart of
Godot's `ParticleProcessMaterial` together with the node settings that shape an
emission cycle and the draw settings. `particle_effect_format_version` is 1,
and a file naming another version, or another `format`, is rejected rather
than migrated. The behaviour it describes is in [Particles](../../particles.md).

```cpp
struct ParticleEffectAsset {
    Guid id{};
    std::uint32_t amount{16};
    float lifetime{1.0F};
    bool one_shot{};
    float preprocess{};
    float explosiveness{};
    float randomness{};
    float lifetime_randomness{};
    bool local_coords{};
    ParticleEmission emission{};
    Vec3 direction{0.0F, 1.0F, 0.0F};
    float spread_degrees{45.0F};
    float flatness{};
    float inherit_velocity{};
    Vec3 gravity{0.0F, -9.8F, 0.0F};
    float wind_influence{};
    std::array<ParticleParameter, particle_parameter_count> parameters{};
    Color color{};
    ParticleGradient color_ramp;
    ParticleGradient color_initial_ramp;
    ParticleCurve alpha_curve;
    ParticleTurbulence turbulence{};
    ParticleCollision collision{};
    ParticleGas gas{};
    ParticleSubEmitter sub_emitter{};
    ParticleDraw draw{};
    ParticleField field{};
    ParticleLight light{};

    ParticleParameter& parameter(ParticleParameterId id) noexcept;
    const ParticleParameter& parameter(ParticleParameterId id) const noexcept;
};
```

`id` comes from the sidecar, not the file. The constructor sets the defaults of
the two parameters that are not zero: `Scale` and `InitialVelocity` are both 1.

## Time

| Field | Meaning |
| --- | --- |
| `amount` | The pool size, 1 to `particle_effect_max_amount` (65536) |
| `lifetime` | Seconds per emission cycle, and the longest a particle lives |
| `one_shot` | Emit one cycle, then stop |
| `preprocess` | Seconds simulated when the emitter restarts |
| `explosiveness` | 0 spreads spawns over the cycle, 1 emits them all at once |
| `randomness` | Jitter of each slot's spawn time, 0 to 1 |
| `lifetime_randomness` | Shortens each particle's life by up to this fraction |
| `local_coords` | Simulate in the emitter's space, so particles move with it |

## Emission and direction

```cpp
struct ParticleEmission {
    ParticleEmissionShape shape{ParticleEmissionShape::Point};
    Vec3 offset{};
    float sphere_radius{1.0F};
    Vec3 box_extents{1.0F, 1.0F, 1.0F};
    Vec3 ring_axis{0.0F, 1.0F, 0.0F};
    float ring_radius{1.0F};
    float ring_inner_radius{};
    float ring_height{};
};
```

`ParticleEmissionShape` is `Point`, `Sphere` (a uniform volume),
`SphereSurface`, `Box` (half extents) or `Ring` (an annulus about `ring_axis`,
area-uniform between the two radii, `ring_height` thick). Positions are in the
emitter's space and take its scale.

A particle leaves along `direction`, rotated by up to `spread_degrees` (a half
angle, 0 to 180) and flattened into a fan by `flatness`, as Godot's
`get_random_direction_from_spread` does. `inherit_velocity` adds that fraction
of the emitter's own velocity.

## Parameters

```cpp
struct ParticleParameter {
    float minimum{};
    float maximum{};
    ParticleCurve curve;
};
```

Each particle picks one value in `[minimum, maximum]` from its seed and
multiplies it by `curve` at its life fraction.

| `ParticleParameterId` | Key | Unit |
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

`particle_parameter_key`, `particle_parameter_label` and
`particle_parameter_from_key` map between the enum, the file key and the label
the editor shows.

## Curves and gradients

```cpp
struct ParticleCurvePoint { float offset{}; float value{1.0F}; };
struct ParticleCurve {
    ParticleCurveInterpolation interpolation{ParticleCurveInterpolation::Linear};
    std::vector<ParticleCurvePoint> points;
};

struct ParticleColor { Color color{}; float alpha{1.0F}; };
struct ParticleGradientStop { float offset{}; ParticleColor value{}; };
struct ParticleGradient { std::vector<ParticleGradientStop> stops; };

float sample_particle_curve(const ParticleCurve& curve, float offset) noexcept;
ParticleColor sample_particle_gradient(const ParticleGradient& gradient,
                                       float offset) noexcept;
void sort_particle_curve(ParticleCurve& curve);
void sort_particle_gradient(ParticleGradient& gradient);
```

Offsets run over a particle's life, 0 to 1. An empty curve samples as 1 and an
empty gradient as opaque white, so neither changes anything until it has a
point. Outside the first and last point the end value holds. `Smooth`
interpolation eases each segment with a smoothstep, which never overshoots the
points. A curve holds at most `particle_curve_max_points` points and a gradient
`particle_gradient_max_stops` stops; the reader sorts both.

`color` multiplies the stop picked from `color_initial_ramp` once per particle
and the stop of `color_ramp` at its age, and `alpha_curve` multiplies the alpha.

## Turbulence, collision and sub emitters

```cpp
struct ParticleTurbulence {
    bool enabled{};
    float strength{1.0F};
    float scale{4.0F};
    Vec3 speed{0.0F, 0.5F, 0.0F};
    float speed_random{0.2F};
};

struct ParticleCollision {
    ParticleCollisionMode mode{ParticleCollisionMode::Disabled};
    float friction{};
    float bounce{};
    bool use_scale{};
};

struct ParticleSubEmitter {
    ParticleSubEmitterMode mode{ParticleSubEmitterMode::Disabled};
    AssetReference effect{};
    float frequency{4.0F};
    std::uint32_t amount{1};
    bool keep_velocity{};
};
```

Turbulence samples curl noise whose features are `scale` metres across,
scrolled at `speed` metres per second, varied per particle by `speed_random`.
`ParticleCollisionMode` is `Disabled`, `Rigid` or `HideOnContact`, and
`ParticleSubEmitterMode` is `Disabled`, `Constant`, `AtEnd` or `AtCollision`.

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

```cpp
struct ParticleDraw {
    ParticleSprite sprite{ParticleSprite::Soft};
    ParticleBillboard billboard{ParticleBillboard::Camera};
    ParticleShading shading{ParticleShading::Unlit};
    ParticleBlend blend{ParticleBlend::Alpha};
    ParticleLayer layer{ParticleLayer::Scene};
    float size{0.25F};
    float energy{1.0F};
    float emission{};
    float velocity_stretch{};
    float soft_distance{0.25F};
    float density{4.0F};
    float ambient_share{0.6F};
    float scatter_anisotropy{0.7F};
    float scatter_floor{0.1F};
    bool self_shadow{true};
    bool receive_shadows{true};
    bool cast_shadows{true};
};
```

| Field | Meaning |
| --- | --- |
| `sprite` | `Soft`, `Disc`, `Smoke`, `Cube`, `Streak` (a quad tapering to a tail, for rain and sparks) or `Ring` (a thin ring, for ripples) |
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

## Field

```cpp
struct ParticleField {
    bool enabled{};
    Vec3 extents{40.0F, 32.0F, 40.0F};
    float density{1.0F};
    Vec3 velocity{0.0F, -9.0F, 0.0F};
    float speed_random{0.15F};
    float size_random{};
    Vec3 sway{};
    float sway_frequency{1.0F};
    float twinkle{};
    float twinkle_rate{1.0F};
    float alpha{1.0F};
    float edge_fade{0.3F};
    float near_fade_start{0.3F};
    float near_fade_end{1.2F};
    float minimum_pixels{1.4F};
    ParticleFieldCover cover{ParticleFieldCover::Stop};
    float impact_ratio{0.1F};
};
```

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
| `extents` | Size of the box in metres, each axis 1 to `particle_field_max_extent` (256) |
| `density` | Particles per cubic metre at an amount ratio of 1, up to `particle_field_max_density` (1024). The count is `density * volume`, at most `particle_field_max_count` (262144) |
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
count is `particle_impact_count(field, drops)`, `impact_ratio` of the drawn
particles, at most `particle_impact_max_count` (65536). `particle_field_count(field,
amount_ratio)` is the number of particles drawn.

```cpp
std::uint32_t particle_field_count(const ParticleField& field, float amount_ratio) noexcept;
```

## Gas

```cpp
struct ParticleGas {
    bool enabled{};
    float spacing{0.8F};
    float pressure{1.5F};
    float viscosity{0.5F};
    float stir{1.0F};
};
```

A gas effect's particles push apart when they come closer than `spacing` times
their mean size, with an acceleration of up to `pressure` m/s², and blend their
velocities towards their neighbours' by `viscosity`. Together with an upward
`gravity` and `Rigid` collision this is what makes smoke fill a room from the
ceiling down and leave through any opening. Gas from different emitters pushes
together, so two plumes crowd one room rather than passing through each other.
`stir`, 0 to 1, is how strongly a moving body drags the gas along with it;
see `ParticleMover` in [ParticleWorld](particles.md).

## Light

```cpp
struct ParticleLight {
    bool enabled{};
    Color color{1.0F, 0.6F, 0.3F};
    float energy{2.0F};
    float range{4.0F};
    float size{0.1F};
    float flicker{};
    bool shadow{true};
};
```

An enabled light makes each emitter of the effect one point light, placed at
the alpha-weighted centre of its live particles, so it follows a fire as it
leans and gutters. `energy` is reached once the live particles' alpha adds up to
half of `amount`, and scales down below that, so a light fades in and out with
its effect. `flicker`, 0 to 1, modulates the energy with a few summed sines of
the emitter's time. `size` is the light's source radius and `shadow` whether it
casts shadows, as on a [point light](light.md). Particle lights count against
the scene's lights like any other.

## Files

```cpp
std::string write_particle_effect_text(const ParticleEffectAsset& effect);
ParticleEffectAsset read_particle_effect_text(std::string_view source);
ParticleEffectAsset load_particle_effect(const std::filesystem::path& path);
Guid save_particle_effect(const ParticleEffectAsset& effect,
                          const std::filesystem::path& path,
                          const std::filesystem::path& backup_directory = {});
std::vector<std::string> validate_particle_effect(const ParticleEffectAsset& effect);
```

The file writes every field, empty curves included, so every key can be set
by path. A field missing from a file takes its default, so
a hand-written effect may name only what it changes. Enumerations are written as
their lower-case keys, `sphere_surface` or `hide_on_contact`, and an unknown key
is rejected with a message naming it rather than read as a default. The
`*_from_key` functions return an empty optional for the same case. A curve point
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

`save_particle_effect` replaces the file through the backup directory, keeps
`id` in the sidecar, and creates a sidecar when `id` is invalid.
A file made before the `field` group and the newer `draw` keys is read as it
always was: they are optional and default to a simulated, scene layer, unlit
effect, so the format version is unchanged. `validate_particle_effect` reports
field extents, density and velocity out of range, fractions outside `[0, 1]`,
a near fade that ends before it starts and an out-of-range scatter
anisotropy, and an empty or oversized pool, a non-positive
lifetime, fractions outside `[0, 1]`, a parameter whose maximum is below its
minimum, curve points and gradient stops outside the lifetime, negative sizes,
a sub emitter amount outside `[1, sub_emitter_max_amount]`, a sub emitter with
no effect, one naming the effect itself, and one that fires on
collision while collision is disabled.
