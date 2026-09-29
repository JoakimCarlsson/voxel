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

| Method | Default | Notes |
| --- | --- | --- |
| `void set_sky_model(SkyModel)` | `Gradient` | |
| `void set_sky_top_color(Color)` | `{0.25, 0.45, 0.85}` | Gradient only. Straight up. |
| `void set_sky_horizon_color(Color)` | `{0.65, 0.75, 0.90}` | Gradient only. At the horizon, blended both ways. |
| `void set_sky_ground_color(Color)` | `{0.20, 0.18, 0.16}` | Straight down in the gradient; the ground's albedo in the physical sky. |
| `void set_sky_energy(float)` | `1` | Multiplies the whole sky, and the ambient drawn from it. Clamped to at least 0. |
| `void set_sky_haze(float)` | `1` | Physical only. Scales the aerosol density: more haze gives a whiter sky, a wider glow round the sun and a redder, dimmer low sun. Clamped to [0, 10]. |
| `void set_star_energy(float)` | `0` | Brightness of the star field. 0 draws no stars. Clamped to at least 0. |
| `void set_star_axis(Vec3)` | `{1, 0, 0}` | The celestial pole: the world direction the star field turns about. Normalized; a zero vector resets it to +X. |
| `void set_star_rotation(float degrees)` | `0` | Turns the star field about `star_axis`, right-handed. A game that turns its sun about the same pole by the same angle keeps the stars in step with it. |

| `SkyModel` | Effect |
| --- | --- |
| `Gradient` | A three-colour vertical gradient. Directional lights are left as authored. Default. |
| `Physical` | Single scattering through an Earth-sized atmosphere of air, aerosols and ozone, lit by every directional light whose [sky mode](light.md) includes the sky. |

Both models add a disc for every directional light whose sky mode includes the
sky, and the stars, which turn by `star_rotation` about `star_axis`.

The physical sky derives everything from the lights. A high sun gives a blue
sky, a low one a bright horizon and an orange sun, and a sun just below the
horizon still lights the upper air, so dusk fades rather than cutting off.
Only the first four sky lights take part; a second, dimmer directional light
opposite the sun makes a moon. The sky also takes over the lights themselves:
each sky light reaches the scene through the air, so its colour and energy
are attenuated by the transmittance towards it from the camera's height, and
once its disc is below the horizon it stops lighting the scene and casting
shadows. A `LightOnly` light is not in the sky and is never attenuated. The
discs and stars are dimmed by the same air, and the ground hides them.

The engine does not move the sun. A day and night cycle is game code that turns
the sun and moon lights, rotates the stars and chooses the star energy; the sky,
ambient light and the lights' colour at the ground follow on their own.

## Ambient light

| Method | Default | Notes |
| --- | --- | --- |
| `void set_ambient_source(AmbientSource)` | `Sky` | |
| `void set_ambient_color(Color)` | `{0.35, 0.38, 0.45}` | Used when the source is `Color`. |
| `void set_ambient_energy(float)` | `1` | Scales whichever source is chosen. Clamped to at least 0. |

| `AmbientSource` | Effect |
| --- | --- |
| `Color` | Ambient is the flat ambient colour. |
| `Sky` | Ambient is averaged from the sky, gradient or physical, so changing the sky or moving a sun changes the fill light. Default. |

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
| `void set_exposure(float)` | `1` | Multiplies the composited colour before tonemapping. In `Auto` mode it compensates the metered exposure instead. Clamped to at least 0.0001. |
| `void set_exposure_mode(ExposureMode)` | `Manual` | |
| `void set_auto_exposure(const AutoExposure&)` | see below | Clamps `minimum` to at least 0.0001, `maximum` to at least `minimum` and `speed` to at least 0. |
| `void set_tonemapper(Tonemapper)` | `Aces` | |

| `ExposureMode` | Effect |
| --- | --- |
| `Manual` | The image is multiplied by `exposure`. Default. |
| `Auto` | The renderer meters the log-average luminance of each frame and adapts towards an exposure that maps it to middle grey, 0.18, then multiplies by `exposure`. |

```cpp
struct AutoExposure {
    float minimum{0.125F};
    float maximum{16.0F};
    float speed{2.0F};
};
```

| Field | Meaning |
| --- | --- |
| `minimum` | The smallest exposure adaptation reaches, for the brightest scenes. |
| `maximum` | The largest, for the darkest. Keeping it low leaves night looking dark rather than lifted to daylight. |
| `speed` | Per second, how quickly the exposure closes on its target, in log space. 0 freezes it. |

Adaptation uses the frame's `delta_seconds`, so a headless run with a fixed
step adapts the same way every time. Metering reads the previous frame, and the
first metered frame snaps to its target. In `Auto` mode the bloom threshold is
compared against exposed colour, so the same threshold works by day and by
night.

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
| `Aces` | Narkowicz ACES fit, with its input scaled by 0.6, applied to each pixel's brightest channel and the pixel scaled by the result, so a bright colour keeps its hue instead of washing out to white. Only highlights more than a stop over the display range roll towards white, fully so five stops over. Default. |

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

## Clouds

```cpp
struct Clouds {
    bool enabled{};
    float coverage{0.45F};
    float density{1.0F};
    float type{0.75F};
    float bottom{1500.0F};
    float thickness{2500.0F};
    float erosion{1.0F};
    Vec3 wind{36.0F, 1.5F, 12.0F};
    float shadow{1.0F};
};
```

| Method | Notes |
| --- | --- |
| `void set_clouds(const Clouds&)` | Clamps `coverage`, `type`, `erosion` and `shadow` to [0, 1], `density` to [0, 10], `bottom` to [0, 20000] and `thickness` to [100, 10000]. |
| `const Clouds& clouds() const` | |

Clouds are a volumetric layer over the whole sky, lit by the same sky lights
as the [sky](#sky), so they are white by day, pink and orange at sunset and
grey under the moon without the game doing anything. They hide the stars and
the sun and moon discs behind them, fade into the haze towards the horizon, and
shade the ground: the brightest scene-lighting sky light is dimmed wherever a
cloud lies between it and the surface. They are drawn only where the camera sees
sky, so geometry is never inside them.

| Field | Meaning |
| --- | --- |
| `enabled` | Disabled clouds cost nothing. |
| `coverage` | How much of the sky is cloud: 0 is clear, the default 0.45 gives scattered fair-weather cumulus, 1 is overcast. The one to animate for weather. It also dims the sky ambient light by up to 40%. |
| `density` | Scales extinction: thin, wispy clouds below 1, heavy ones above. |
| `type` | 0 is flat stratus, 0.5 stratocumulus, 1 towering cumulus; the default 0.75 is cumulus. A weather map varies it around this value. |
| `bottom` | Metres above the ground where the layer starts. |
| `thickness` | Metres from the bottom of the layer to its top. |
| `erosion` | How strongly small-scale noise eats the cloud edges into wisps. |
| `wind` | Metres per second the clouds drift. The default is faster than real wind at cloud height, so the drift reads from the ground; the vertical part makes them churn and change shape as they go. The renderer advances the drift by each frame's `delta_seconds`, in the editor as well as the game. |
| `shadow` | How dark cloud shadows on the ground are: 0 casts none. |

How they are rendered is in [Rendering](../../rendering.md#clouds).

## Example

```cpp
voxel::Environment& environment = scene.environment();
environment.set_background_mode(voxel::BackgroundMode::Sky);
environment.set_sky_model(voxel::SkyModel::Physical);
environment.set_star_energy(0.5F);
environment.set_ambient_source(voxel::AmbientSource::Sky);
environment.set_ambient_occlusion_enabled(true);
environment.set_exposure_mode(voxel::ExposureMode::Auto);
environment.set_tonemapper(voxel::Tonemapper::Aces);
environment.set_fog(voxel::Fog{.enabled = true, .density = 0.05F, .height = 2.0F});
environment.set_clouds(voxel::Clouds{.enabled = true, .coverage = 0.6F});
```

Changing any environment setting drops the denoiser's history limit for that
frame, so the image re-converges rather than smearing.

See also: [Scene](scene.md), [Light](light.md),
[Rendering](../../rendering.md).
