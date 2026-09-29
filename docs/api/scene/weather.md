# Weather

```cpp
#include <voxel/weather.hpp>
```

The weather a game asks the renderer to show: how hard it rains or snows, how
wet or snowy the ground is, which way the wind blows and how bright a lightning
flash is. Exactly one `Weather` exists
per [Scene](scene.md), reached with `scene.weather()`. It is always present,
starts with nothing happening and is runtime state: it is not authored, saved
or shown in the editor.

The engine draws what it is told and decides nothing. It has no notion of a
forecast, a season, a climate, a preset or a transition. A game owns what the
weather is, when it changes and how it blends from one state to the next, and
sets these values every frame; blending is a linear interpolation of the
numbers below, which the game does. Fog and clouds are not repeated here: a game
changes them through [Environment](environment.md) (`Fog`, `Clouds`) in the same
place.

Every setter clamps rather than throwing.

## Wind

| Method | Default | Notes |
| --- | --- | --- |
| `void set_wind(Vec3 velocity) noexcept` | `{0, 0, 0}` | Metres per second the air moves. Clamped to a speed of 200. |
| `Vec3 wind() const noexcept` | | For a game's own systems to read: audio, grass, physics forces. |

The renderer tilts precipitation with it, and `Scene::advance_particles` hands it
to the [particle world](particles.md), where an effect with a non-zero
`wind_influence` is pushed along by it. The engine does not move the clouds with
it: `Clouds::wind` stays the game's to set, so a game may drive both from one
number or not.

## Precipitation

```cpp
enum class PrecipitationKind : std::uint8_t { Rain, Snow };

struct Precipitation {
    PrecipitationKind kind{PrecipitationKind::Rain};
    float intensity{};
    float fall_speed{9.0F};
    float size{0.012F};
    float streak{0.05F};
    float radius{24.0F};
    float height{32.0F};
    float brightness{1.0F};
    float wind_drift{0.6F};
    Color color{0.75F, 0.8F, 0.9F};
};
```

| Method | Notes |
| --- | --- |
| `void set_precipitation(const Precipitation&) noexcept` | Clamps `intensity` and `wind_drift` to [0, 1], `fall_speed` to [0.1, 60], `size` to [0.001, 0.5], `streak` to [0, 0.5], `radius` and `height` to [4, 96] and `brightness` to at least 0. |
| `const Precipitation& precipitation() const noexcept` | |
| `Precipitation::rain(float intensity)`, `Precipitation::snow(float intensity)` | Values that suit each kind: rain is thin streaks falling at 9 m/s, snow soft flakes drifting at 1.4 m/s. |

| Field | Meaning |
| --- | --- |
| `kind` | `Rain` draws stretched streaks. `Snow` draws round flakes that sway as they fall. |
| `intensity` | 0 draws nothing and costs nothing. 1 is the densest fall, about 3 drops per cubic metre of the volume, capped at 131072 drops. |
| `fall_speed` | Metres per second. Each drop varies by 15% around it. |
| `size` | Width of a streak, or the diameter of a flake, in metres. A drop thinner than about a pixel is drawn a pixel wide and faded by the difference. |
| `streak` | Seconds of travel a streak shows, so its length in metres is `fall_speed * streak`. Snow usually leaves it near 0. |
| `radius`, `height` | Half width and full height in metres of the box of precipitation that follows the camera. Drops fade out towards its edges. |
| `brightness` | Scales how brightly the drops are lit. Each drop is lit by a share of the ambient light and by every light that reaches it, point and spot lights as well as the sun and moon, scattered towards the camera in a forward lobe, so rain shows in the cone of a lamp and against the sun, and is nearly invisible in the dark. |
| `wind_drift` | How much of the horizontal wind the drops take on, 0 to 1. The renderer integrates wind and fall speed over time, so changing either bends the fall gradually instead of moving the drops that are already in the air. |
| `color` | Tint of the lit drops. |

Precipitation follows the camera and is drawn after temporal antialiasing, so
fast streaks stay sharp, into an HDR layer that the tone map composes under the
scene exposure. Each drop is tested against the depth buffer, so geometry hides
the drops behind it, and against the shelter map (below), so a drop stops where
it meets a roof and never falls inside.

## Surfaces

```cpp
struct SurfaceWeather {
    float wetness{};
    float puddles{};
    float snow{};
    float sheltered_wetness{0.15F};
    Color snow_color{0.92F, 0.94F, 0.98F};
};
```

| Method | Notes |
| --- | --- |
| `void set_surface(const SurfaceWeather&) noexcept` | Clamps the first four to [0, 1]. |
| `const SurfaceWeather& surface() const noexcept` | |

| Field | Meaning |
| --- | --- |
| `wetness` | 0 is dry, 1 is soaked. Wet surfaces darken and turn glossy, and how much colour they lose depends on the material: a rough, non-metallic surface such as concrete, plaster or brick darkens by up to half, a metal not at all, while all of them gain gloss. A glossy surface mirrors what is around it (see below). |
| `puddles` | The fraction of exposed, upward facing surface that is under standing water, in patches: darker and near mirror smooth. |
| `snow` | The fraction of exposed surface under snow. Snow covers voxels whole, on top faces first and sparsely down the sides once `snow` passes 0.55, so it builds up as blocks in the way voxel art does. Emissive and transmissive voxels stay bare. |
| `sheltered_wetness` | The share of `wetness` that reaches sheltered surfaces. Snow and puddles never do. |
| `snow_color` | The colour of snow. |

The state applies where the primary pass writes the G-buffer, so lighting,
reflections and shadows all see the wet or snowy surface. Wetness and snow are
whatever the game says they are; the engine does not make a surface wetter
because it is raining. A game raises `wetness` while it rains and lowers it as
the ground dries.

## Shelter

A surface, or a drop, is sheltered when a solid voxel lies above it. Each frame
the renderer builds a 256 by 256 top-down map of the height of the highest solid
voxel over every column near the camera, with a ray per texel through the world
volume, so a roof built or broken during play changes what is sheltered on the
next frame. It covers `shelter_extent` metres, or twice the precipitation radius
if that is larger, snapped to its texels, and columns outside it count as open.
It is only built while precipitation, wetness, puddles or snow are set.

| Method | Default | Notes |
| --- | --- | --- |
| `void set_shelter_extent(float meters) noexcept` | `96` | Width of the map, clamped to [16, 512]. A smaller extent gives finer texels: 96 m is 0.375 m. |
| `float shelter_extent() const noexcept` | | |

## Lightning

```cpp
struct Lightning {
    float flash{};
    Color color{0.75F, 0.82F, 1.0F};
};
```

| Method | Notes |
| --- | --- |
| `void set_lightning(const Lightning&) noexcept` | Clamps `flash` to at least 0. |
| `const Lightning& lightning() const noexcept` | |

`flash * color` is added to the ambient light for the frame. It lights the
scene from every side, the fog, and the clouds, which take their ambient light
from it, so a flash lights the underside of a storm. The engine keeps no bolt, no
schedule and no thunder. A game sets `flash` from its own envelope each frame,
draws a bolt as it likes (the materials project emits glowing, stretched
[particles](particles.md) along a jagged path), and plays thunder after the
delay the strike's distance calls for.

## Reflections

While any surface weather is set, every surface whose roughness is under 0.3, wet ones and glossy plastic or metal alike, traces one mirror ray per 2x2 block of pixels, at half resolution, through the world volume, up to 60 m, and adds what it sees, weighted by Fresnel reflectance. Wet ground reflects at least 12% head on, so that puddles read as water. The ray sees the sky, lit voxels (unshadowed, but dimmed by the cloud shadow) and emissive voxels, so lamps, neon and windows appear mirrored in a wet street. Under overcast clouds the sky it sees is the ambient light, not the clear sky, and a far hit fades into the sky through fog. Reflections are not traced while the state is at rest.

## Cost

At 1920 by 1080 on the profiling scene, the shelter map costs about 0.07 ms and
a full storm's 88 000 drops about 0.03 ms. The tone map
reads one more image while precipitation is on. Wetness and snow add a texel
read to the primary pass, and the reflections add about 0.25 ms.

See also: [Environment](environment.md), [Particles](particles.md),
[Scene](scene.md), [Rendering](../../rendering.md).
