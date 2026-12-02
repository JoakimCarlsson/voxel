# Weather

```rust
use voxel_engine::render::{Lightning, SurfaceWeather, Weather};
```

The weather state a game asks the renderer to show: which way the wind blows,
how wet or snowy the ground is and how bright a lightning flash is, plus the
cover map that keeps all of it out from under roofs. Exactly one `Weather`
(`voxel_render::frame::Weather`) exists per [Scene](scene.md), reached with
`scene.weather()` and `scene.weather_mut()`. It is always present, starts with nothing happening and is runtime state: it is not
authored, saved or shown in the editor.

The engine draws what it is told and decides nothing. It has no notion of a
forecast, a season, a climate, a preset or a transition. A game owns what the
weather is, when it changes and how it blends from one state to the next, and
sets these values every frame; blending is a linear interpolation of the
numbers below, which the game does. Fog and clouds are not repeated here: a game
changes them through [Environment](environment.md) (`fog`, `clouds`) in the same
place.

Rain, snow, dust, ash, leaves and fireflies are not weather state. They are
ordinary [particle effects](particle-effect.md) in field mode, authored as
`.particles` files and driven by a game through an emitter's amount ratio and
tint, so the engine has no word "rain" in it. See
[Particles](../../particles.md#field-effects).

Every setter clamps rather than failing. The fields are public, but writing one
directly skips the clamp, so use the setters.

## Wind

| Member | Default | Notes |
| --- | --- | --- |
| `fn set_wind(&mut self, velocity: Vec3)` | `{0, 0, 0}` | Metres per second the air moves. Scaled down to a speed of `Weather::MAX_WIND_SPEED`, 200. |
| `wind: Vec3` | | For a game's own systems to read: audio, grass, physics forces. |

`Scene::advance_particles` hands `wind` to the [particle world](particles.md), where
an effect with a non-zero `wind_influence` is pushed along by it, field
effects included: a field effect integrates the wind over time, so changing it
bends the fall gradually instead of moving the particles that are already in
the air. The engine does not move the clouds with it: `Clouds::wind` stays the
game's to set, so a game may drive both from one number or not.

## Surfaces

```rust
pub struct SurfaceWeather {
    pub wetness: f32,         // 0.0
    pub puddles: f32,         // 0.0
    pub snow: f32,            // 0.0
    pub covered_wetness: f32, // 0.15
    pub snow_color: Color,    // {0.92, 0.94, 0.98}
}
```

| Member | Notes |
| --- | --- |
| `fn set_surface(&mut self, SurfaceWeather)` | Clamps the first four to [0, 1]. |
| `surface: SurfaceWeather` | |

| Field | Meaning |
| --- | --- |
| `wetness` | 0 is dry, 1 is soaked. Wet surfaces darken and turn glossy, and how much colour they lose depends on the material: a rough, non-metallic surface such as concrete, plaster or brick darkens by up to half, a metal not at all, while all of them gain gloss. A glossy surface mirrors what is around it (see below). |
| `puddles` | The fraction of exposed, upward facing surface that is under standing water, in patches: darker and near mirror smooth, so lamps and the sky show in them as soft blurs. |
| `snow` | The fraction of exposed surface under snow. Snow covers voxels whole, on top faces first and sparsely down the sides once `snow` passes 0.55, so it builds up as blocks in the way voxel art does. Emissive and transmissive voxels stay bare. |
| `covered_wetness` | The share of `wetness` that reaches surfaces under cover. Snow and puddles never do. |
| `snow_color` | The colour of snow. |

The state applies where the primary pass writes the G-buffer, so lighting,
reflections and shadows all see the wet or snowy surface. Wetness and snow are
whatever the game says they are; the engine does not make a surface wetter
because it is raining. A game raises `wetness` while it rains and lowers it as
the ground dries.

## Cover map

A surface, or a falling particle, is covered when a solid voxel lies above it.
Each frame the renderer builds a 256 by 256 top-down map of the height of the
highest solid voxel over every column near the camera, with a ray per texel
through the world volume, so a roof built or broken during play changes what is
covered on the next frame. It covers `cover_extent` metres, or as much as
the [field effects](particle-effect.md#field) that use it need to reach their
whole box, if that is larger, snapped to its texels, and columns outside it
count as open. It is only built while wetness, puddles or snow are set, or a
field effect with `cover: stop` is drawn.

The cover map serves three things: surfaces under cover skip wetness and snow, a
field particle with `cover: stop` disappears where it meets the highest solid
voxel of its column, and a field effect's impacts land on that height, on
ground and roofs alike and never indoors.

| Member | Default | Notes |
| --- | --- | --- |
| `fn set_cover_extent(&mut self, meters: f32)` | `96` | Width of the map, clamped to [`Weather::MIN_COVER_EXTENT`, `Weather::MAX_COVER_EXTENT`], 16 to 512. A smaller extent gives finer texels: 96 m is 0.375 m. |
| `cover_extent: f32` | | |

## Lightning

```rust
pub struct Lightning {
    pub flash: f32,   // 0.0
    pub color: Color, // {0.75, 0.82, 1.0}
}
```

| Member | Notes |
| --- | --- |
| `fn set_lightning(&mut self, Lightning)` | Clamps `flash` to at least 0. |
| `lightning: Lightning` | |

`flash * color` is added to the ambient light for the frame. It lights the
scene from every side, the fog, and the clouds, which take their ambient light
from it, so a flash lights the underside of a storm. The engine keeps no bolt, no
schedule and no thunder. A game sets `flash` from its own envelope each frame,
draws a bolt as it likes (a demo can emit glowing, stretched
[particles](particles.md) along a jagged path), and plays thunder after the
delay the strike's distance calls for.

## Reflections

Every surface whose roughness is under 0.4, wet ones and glossy plastic or metal alike, traces one mirror ray per 2x2 block of pixels, at half resolution, through the world volume, up to 32 m, a rougher one takes a noise-free sheen of the sky and the ambient light instead, and adds what it sees, weighted by Fresnel reflectance, whether or not any surface weather is set: polished metal mirrors the street on a dry day too. Under surface weather the reflectance is raised, so wet ground reflects at least 12% head on and puddles read as water. The ray sees the sky, lit voxels (unshadowed, but dimmed by the cloud shadow) and emissive voxels, so lamps, neon and windows appear mirrored in a wet street. Under overcast clouds the sky it sees is the ambient light, not the clear sky, and a far hit fades into the sky through fog. A frame with no glossy surface in view traces no mirror ray.

## Example

```rust
let weather = scene.weather_mut();
weather.set_wind(Vec3::new(6.0, 0.0, 2.0));
weather.set_surface(SurfaceWeather {
    wetness: 0.8,
    puddles: 0.4,
    ..SurfaceWeather::default()
});
weather.set_lightning(Lightning {
    flash: 2.0,
    ..Lightning::default()
});
```

## Cost

At 1920 by 1080 on the profiling scene, the cover map costs about 0.07 ms.
Wetness and snow add a texel read to the primary pass, and the reflections add
about 0.25 ms.

See also: [Environment](environment.md), [Particle effect](particle-effect.md),
[Particles](particles.md), [Scene](scene.md), [Rendering](../../rendering.md).
