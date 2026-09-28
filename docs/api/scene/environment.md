# Environment

```cpp
#include <voxel/environment.hpp>
```

Per-scene settings that are not attached to any object: what the camera sees
where nothing is hit, where ambient light comes from, how strong ambient
occlusion is, how thick the fog is, and how the final image is exposed and
tonemapped. TAA and soft shadows are also configured here.

Exactly one exists per [Scene](scene.md), reached with `scene.environment()`.
It is always present and cannot be created or destroyed.

Every setter clamps rather than throwing.

## Background

| Method | Default | Notes |
| --- | --- | --- |
| `void set_background_mode(BackgroundMode)` | `Sky` | |
| `void set_background_color(Color)` | `{0.018, 0.024, 0.035}` | Used when the mode is `Color`. |

| `BackgroundMode` | Effect |
| --- | --- |
| `Color` | Rays that hit nothing take the flat background colour. |
| `Sky` | Rays that hit nothing take the gradient sky. Default. |

## Sky

The sky is a three-colour vertical gradient plus a disc for every directional
light whose [sky mode](light.md) includes the sky.

| Method | Default | Notes |
| --- | --- | --- |
| `void set_sky_top_color(Color)` | `{0.25, 0.45, 0.85}` | Straight up. |
| `void set_sky_horizon_color(Color)` | `{0.65, 0.75, 0.90}` | At the horizon, blended both ways. |
| `void set_sky_ground_color(Color)` | `{0.20, 0.18, 0.16}` | Straight down. |
| `void set_sky_energy(float)` | `1` | Multiplies the whole gradient. Clamped to at least 0. |

## Ambient light

| Method | Default | Notes |
| --- | --- | --- |
| `void set_ambient_source(AmbientSource)` | `Sky` | |
| `void set_ambient_color(Color)` | `{0.35, 0.38, 0.45}` | Used when the source is `Color`. |
| `void set_ambient_energy(float)` | `1` | Scales whichever source is chosen. Clamped to at least 0. |

| `AmbientSource` | Effect |
| --- | --- |
| `Color` | Ambient is the flat ambient colour. |
| `Sky` | Ambient is averaged from the sky gradient, so changing the sky changes the fill light. Default. |

Ambient is multiplied by ambient occlusion per pixel, so it darkens in creases
rather than flooding the scene flatly.

## Ambient occlusion

| Method | Default | Notes |
| --- | --- | --- |
| `void set_ambient_occlusion_enabled(bool)` | `true` | Disabling skips the occlusion rays entirely. |
| `void set_ambient_occlusion_distance(float meters)` | `2.4` | Ray length, clamped to [0.1, 50]. Shorter is cheaper and more contact-like. |
| `void set_ambient_occlusion_intensity(float)` | `1` | Clamped to [0, 1]. 0 leaves ambient unoccluded. |

## Exposure and tonemapping

| Method | Default | Notes |
| --- | --- | --- |
| `void set_exposure(float)` | `1` | Multiplies the composited colour before tonemapping. Clamped to at least 0.0001. |
| `void set_tonemapper(Tonemapper)` | `Aces` | |

Bloom is applied to temporally resolved HDR colour before exposure and tone
mapping. A five-level half-resolution pyramid uses a soft brightness threshold.

| Method | Default | Notes |
| --- | --- | --- |
| `void set_bloom_enabled(bool)` | `true` | Enables HDR bloom. |
| `void set_bloom_threshold(float)` | `1` | Threshold in linear HDR units, clamped to at least 0. |
| `void set_bloom_intensity(float)` | `0.08` | Contribution before exposure, clamped to [0, 1]. |

| `Tonemapper` | Effect |
| --- | --- |
| `Linear` | No curve. Values above 1 clip. |
| `Aces` | Narkowicz ACES fit, with its input scaled by 0.6. Default. |

Because light energy is artistic rather than physical, exposure is the knob to
reach for when a scene is too bright or too dark overall, and light energy is
the knob for the balance between lights.

## Antialiasing and shadows

| Method | Default | Notes |
| --- | --- | --- |
| `void set_taa_enabled(bool)` | `true` | Disabling uses pixel-centre samples and current-frame colour. |
| `void set_taa_history_weight(float)` | `0.92` | Maximum weight of valid previous HDR colour, clamped to [0, 0.95]. Lower values respond faster but smooth edges less. |
| `void set_soft_shadows_enabled(bool)` | `true` | Disabling traces toward each light's centre for hard shadows. |
| `void set_shadow_softness(float)` | `1` | Scales the stochastic shadow-ray spread from each light's [size](light.md), clamped to [0, 4]. Zero gives hard shadows. It does not change the light's direct illumination or sun disc. |

Each method has a getter with the same name minus `set_`. The editor exposes
these controls in **Scene Settings**, and scene files save their values.

## Fog

```cpp
struct Fog {
    bool enabled{};
    Color color{0.82F, 0.86F, 0.92F};
    float density{0.03F};
    float height{0.0F};
    float falloff{0.2F};
    float anisotropy{0.6F};
    float distance{60.0F};
    float ambient{1.0F};
};
```

| Method | Notes |
| --- | --- |
| `void set_fog(const Fog&)` | Clamps `density`, `falloff` and `ambient` to at least 0, `anisotropy` to [-0.95, 0.95] and `distance` to [1, 500]. |
| `const Fog& fog() const` | |

Fog is volumetric: light scatters in it, so a sunbeam through a hole in a roof
shows as a shaft and a fire glows through the haze around it, and voxel grids
and [smoke](../../particles.md) cast shadows into it.

| Field | Meaning |
| --- | --- |
| `enabled` | Disabled fog costs no marching. |
| `color` | Scattering albedo: the colour lit fog takes. |
| `density` | Extinction per metre at and below `height`. |
| `height` | World height, in metres, below which the fog is at full density. |
| `falloff` | Per metre above `height`, the exponent by which the density thins. 0 is uniform fog. |
| `anisotropy` | Henyey-Greenstein `g`: positive scatters forward, so shafts glow when looking towards the light. |
| `distance` | Metres the fog is marched from the camera; beyond it nothing is fogged. |
| `ambient` | Scales the ambient light the fog scatters, so shadowed fog is not black. |

How it is rendered is in [Rendering](../../rendering.md#fog-passes).

## Example

```cpp
voxel::Environment& environment = scene.environment();
environment.set_background_mode(voxel::BackgroundMode::Sky);
environment.set_sky_top_color(voxel::Color{0.25F, 0.45F, 0.85F});
environment.set_ambient_source(voxel::AmbientSource::Sky);
environment.set_ambient_occlusion_enabled(true);
environment.set_exposure(0.8F);
environment.set_tonemapper(voxel::Tonemapper::Aces);
environment.set_fog(voxel::Fog{.enabled = true, .density = 0.05F, .height = 2.0F});
```

Changing any environment setting drops the denoiser's history limit for that
frame, so the image re-converges rather than smearing.

See also: [Scene](scene.md), [Light](light.md),
[Rendering](../../rendering.md).
