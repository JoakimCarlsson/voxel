# Environment

```rust
use voxel_engine::document::{EnvironmentSettings, SkyModel, Tonemapper};
```

Per-scene settings that are not attached to any object: what the camera sees
where nothing is hit, where ambient light comes from, how strong ambient
occlusion is, how thick the fog is, and how the final image is exposed and
tonemapped. TAA, soft shadows, depth of field and motion blur are also
configured here.

Exactly one exists per [Scene](scene.md), a `voxel_stage::SceneEnvironment`
reached with `scene.environment()` and `scene.environment_mut()`. It is always
present and cannot be created or destroyed.

## Reading and writing

The environment is described by an `EnvironmentSettings` value, the same record
a scene file saves. Changing a setting is a read, edit and apply:

```rust
let mut settings = scene.environment().settings();
settings.exposure = 0.8;
settings.fog.enabled = true;
scene.environment_mut().apply_settings(&settings);
```

| Method | Notes |
| --- | --- |
| `fn settings(&self) -> EnvironmentSettings` | The current settings in their authored form. |
| `fn apply_settings(&mut self, &EnvironmentSettings)` | Takes every setting, applying the limit of each. Nothing throws: values outside a limit are clamped. |
| `fn values(&self) -> &Environment<'static>` | The settings as the renderer reads them, `voxel_engine::render::Environment`, with the same limits applied. |
| `fn set_sky_energy(&mut self, f32)` | Single-value shortcuts that skip the round trip: sky energy, clamped to at least 0. |
| `fn set_exposure(&mut self, f32)` | Clamped to at least 0.0001. |
| `fn set_ambient_occlusion_distance(&mut self, meters: f32)` | Clamped to [0.1, 50]. |
| `fn set_ambient_occlusion_intensity(&mut self, f32)` | Clamped to [0, 1]. |
| `fn set_cloud_weather_map(&mut self, Option<WeatherImage>)` | See [Clouds](#clouds). |

A scene file's own settings default to a flat `Color` background, so a loaded
scene that does not say otherwise starts with `background_mode` `Color`; an
environment nothing has loaded into starts with `Sky`, the default in the tables
below. The editor exposes these controls in **Scene Settings**, and scene files
save their values.

`voxel_engine::document::write_environment(&settings)` converts the record to
a JSON value; `read_environment(Some(&value))` reads one back. The editor uses
these functions to stream changes to a running game, which applies them before
the next rendered frame. Only changes to the scene being played are streamed.

## Background

| Setting | Default | Notes |
| --- | --- | --- |
| `background_mode: BackgroundMode` | `Sky` | |
| `background: Color` | `{0.018, 0.024, 0.035}` | Used when the mode is `Color`. |

| `BackgroundMode` | Effect |
| --- | --- |
| `Color` | Rays that hit nothing take the flat background colour. |
| `Sky` | Rays that hit nothing take the sky. Default. |

## Sky

| Setting | Default | Notes |
| --- | --- | --- |
| `sky_model: SkyModel` | `Gradient` | |
| `sky_top: Color` | `{0.25, 0.45, 0.85}` | Gradient only. Straight up. |
| `sky_horizon: Color` | `{0.65, 0.75, 0.90}` | Gradient only. At the horizon, blended both ways. |
| `sky_ground: Color` | `{0.20, 0.18, 0.16}` | Straight down in the gradient; the ground's albedo in the physical sky. |
| `sky_energy: f32` | `1` | Multiplies the whole sky, and the ambient drawn from it. Clamped to at least 0. |
| `sky_haze: f32` | `1` | Physical only. Scales the aerosol density: more haze gives a whiter sky, a wider glow round the sun and a redder, dimmer low sun. Clamped to [0, 10]. |
| `star_energy: f32` | `0` | Brightness of the star field. 0 draws no stars. Clamped to at least 0. |
| `star_axis: Vec3` | `{1, 0, 0}` | The celestial pole: the world direction the star field turns about. Normalized; a zero vector resets it to +X. |
| `star_rotation: f32` | `0` | Degrees. Turns the star field about `star_axis`, right-handed. A game that turns its sun about the same pole by the same angle keeps the stars in step with it. |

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

## Atmosphere

```rust
pub struct Atmosphere {
    pub planet_radius: f32,
    pub height: f32,
    pub rayleigh: Color,
    pub rayleigh_height: f32,
    pub mie_height: f32,
    pub mie_anisotropy: f32,
    pub ozone: f32,
}
```

`EnvironmentSettings::atmosphere`, applied with the limits `planet_radius` to
[1000, 1e8], `height` to [100, 1e6], `rayleigh` and `ozone` to at least 0, the
two scale heights to at least 1 and `mie_anisotropy` to [-0.95, 0.95]. The
planet and its air under the physical sky. The defaults are Earth.

| Field | Default | Meaning |
| --- | --- | --- |
| `planet_radius` | `6360000` | Metres. A smaller planet curves the horizon and the cloud layer sooner. |
| `height` | `100000` | Metres from the ground to the top of the atmosphere. |
| `rayleigh` | `{1, 1, 1}` | Multiplies Earth's Rayleigh scattering per channel. It sets the colour of the clear sky and of sunsets: more blue gives a deeper sky, swapping red and blue gives a butterscotch sky with blue sunsets. |
| `rayleigh_height` | `8000` | Metres over which the air thins by `e`. |
| `mie_height` | `1200` | Metres over which the haze thins by `e`. `sky_haze` sets how much haze there is. |
| `mie_anisotropy` | `0.8` | Henyey-Greenstein `g` of the haze: how tightly it glows around the sun. |
| `ozone` | `1` | Multiplies the ozone layer, which deepens twilight blue. 0 removes it. |

## Ambient light

| Setting | Default | Notes |
| --- | --- | --- |
| `ambient_source: AmbientSource` | `Sky` | |
| `ambient: Color` | `{0.35, 0.38, 0.45}` | Used when the source is `Color`. |
| `ambient_energy: f32` | `1` | Scales whichever source is chosen. Clamped to at least 0. |

| `AmbientSource` | Effect |
| --- | --- |
| `Color` | Ambient is the flat ambient colour. |
| `Sky` | Ambient is averaged from the sky, gradient or physical, so changing the sky or moving a sun changes the fill light. Default. |

With the `Sky` source the ambient light reaches a surface as far as the sky is
open to it: the renderer traces ambient rays from every surface (see ambient
occlusion below), so a crease is dark, a room behind a doorway dim, and a hole
broken into a wall lets light in within a few frames. What no ambient ray is
traced for, particles, water and glass, is scaled by a volume the renderer
keeps around the camera of how much of the sky's light arrives at each point.
Every surface also receives a faint constant light, so a sealed space is dim
and not black; light it with a [light](light.md). Lightning is ambient light
and is kept out the same way.

With the `Color` source the ambient light is flat: it is the same everywhere,
underground too, and only ambient occlusion darkens it.

## Ambient occlusion

| Setting | Default | Notes |
| --- | --- | --- |
| `ambient_occlusion: bool` | `true` | Disabling skips the ambient rays entirely: every surface then takes the ambient light in full, tilted only by which way it faces. |
| `ambient_occlusion_distance: f32` | `2.4` | Ray length, clamped to [0.1, 50]. A ray that is stopped dims the light by how near the hit is as a share of this, so nothing further than this darkens a surface. A short distance darkens creases only; a long one, 20 m or so, also dims the ground under an overhang and the foot of a street between tall buildings. |
| `ambient_occlusion_intensity: f32` | `1` | Clamped to [0, 1]. 0 leaves ambient unoccluded by nearby surfaces. |

`Environment` (`values()`) names these `ao_enabled`, `ao_distance` and
`ao_intensity`.

## Exposure and tonemapping

| Setting | Default | Notes |
| --- | --- | --- |
| `exposure: f32` | `1` | Multiplies the composited colour before tonemapping. In `Auto` mode it compensates the metered exposure instead. Clamped to at least 0.0001. |
| `exposure_mode: ExposureMode` | `Manual` | |
| `auto_exposure: AutoExposure` | see below | Clamps `minimum` and `key` to at least 0.0001, `maximum` to at least `minimum` and `speed` to at least 0. |
| `tonemapper: Tonemapper` | `Exponential` | |
| `saturation: f32` | `1` | Mixes the exposed colour away from its grey: 0 is monochrome, above 1 more vivid. Clamped to [0, 4]. |
| `color_balance: Color` | `{1, 1, 1}` | Multiplies the exposed colour before the tone curve. |
| `gamma: f32` | `1` | The tone mapped colour is raised to `1 / gamma`: below 1 darkens the midtones, above brightens them. Clamped to [0.1, 4]. |

| `ExposureMode` | Effect |
| --- | --- |
| `Manual` | The image is multiplied by `exposure`. Default. |
| `Auto` | The renderer meters the brightness of each frame, mostly in the middle of the view, and adapts towards the exposure `key / brightness`, within `minimum` and `maximum`, then multiplies by `exposure`. |

```rust
pub struct AutoExposure {
    pub minimum: f32, // 1.0
    pub maximum: f32, // 5.0
    pub speed: f32,   // 3.0
    pub key: f32,     // 0.5
}
```

| Field | Meaning |
| --- | --- |
| `minimum` | The smallest exposure adaptation reaches, for the brightest scenes. |
| `maximum` | The largest, for the darkest. Keeping it low leaves night looking dark rather than lifted to daylight. |
| `speed` | Per second, how quickly the exposure closes on its target. 0 freezes it. |
| `key` | The brightness the metered mean of the image is exposed to; lower gives a darker, moodier image, higher a brighter one. The mean is of the brightness itself, so a night lit by a few lamps meters as its lamps and stays dark between them. |

Adaptation uses the frame's `delta_seconds`, so a headless run with a fixed
step adapts the same way every time. Metering reads the previous frame, and the
first metered frame snaps to its target. In `Auto` mode the bloom threshold is
compared against exposed colour, so the same threshold works by day and by
night.

Bloom is applied to temporally resolved HDR colour before exposure and tone
mapping. What a pixel's strongest channel lies over the threshold blooms, up
to a fixed ceiling, so a lamp glows as much as a white wall in the sun and no
light source floods the image; a five-level half-resolution pyramid blurs it
and a faint sideways streak is mixed in.

| Setting | Default | Notes |
| --- | --- | --- |
| `bloom_enabled: bool` | `true` | Enables HDR bloom. |
| `bloom_threshold: f32` | `1` | Threshold in linear HDR units, clamped to at least 0. |
| `bloom_intensity: f32` | `0.08` | Contribution before exposure, clamped to [0, 1]. |

| `Tonemapper` | Effect |
| --- | --- |
| `Linear` | No curve. Values above 1 clip. |
| `Exponential` | `1 - exp(-c)` per channel: linear near black, with a shoulder that nears one and never clips, so bright colours fade toward white. Default. |
| `Aces` | Narkowicz ACES fit, with its input scaled by 0.6, applied to each pixel's brightest channel and the pixel scaled by the result, so bright colours keep their hue at any intensity. |

Because light energy is artistic rather than physical, exposure is the knob to
reach for when a scene is too bright or too dark overall, and light energy is
the knob for the balance between lights.

## Antialiasing and shadows

| Setting | Default | Notes |
| --- | --- | --- |
| `taa_enabled: bool` | `true` | Disabling uses pixel-centre samples and current-frame colour. |
| `taa_history_weight: f32` | `0.92` | Maximum weight of valid previous HDR colour, clamped to [0, 0.95]. Lower values respond faster but smooth edges less. |
| `soft_shadows_enabled: bool` | `true` | Disabling traces toward each light's centre for hard shadows. |
| `shadow_softness: f32` | `1` | Scales the stochastic shadow-ray spread from each light's [size](light.md), clamped to [0, 4]. Zero gives hard shadows. It does not change the light's direct illumination or sun disc. |

## Depth of field and motion blur

```rust
pub struct DepthOfField {
    pub enabled: bool,       // false
    pub auto_focus: bool,    // true
    pub focus_distance: f32, // 10
    pub aperture: f32,       // 0.02
    pub max_radius: f32,     // 12
}

pub struct MotionBlur {
    pub enabled: bool, // false
    pub shutter: f32,  // 0.5
}
```

`depth_of_field` and `motion_blur` run on the anti-aliased HDR colour, motion
blur first, before bloom, exposure and tone mapping, so bloom glows from the
blurred image.

| `DepthOfField` | Notes |
| --- | --- |
| `enabled` | Enables depth of field. |
| `auto_focus` | Focuses on the harmonic mean distance of a small disc in the middle of the view, eased over about a sixth of a second. Off uses `focus_distance`. |
| `focus_distance` | Manual focus distance in metres, clamped to [0.1, 10000]. |
| `aperture` | Lens aperture in metres, clamped to [0, 1]. The blur diameter, as a share of the image height, is the aperture times the difference between the inverse focus distance and the inverse distance of the pixel, so blur grows fast in front of the focus and levels off behind it. 0 turns the effect off. |
| `max_radius` | Largest blur radius in pixels, clamped to [1, 32]. The gather costs about the square of the radius in taps where the image is blurred. |

| `MotionBlur` | Notes |
| --- | --- |
| `enabled` | Enables motion blur. |
| `shutter` | Share of a frame the shutter stays open, clamped to [0, 1]: 0.5 is a 180 degree shutter. Each pixel's streak is its screen motion over the last frame times the shutter, from the camera and from each grid's own motion, capped at 4% of the image height. 0 turns the effect off. |

## Fog

```rust
pub struct Fog {
    pub enabled: bool,    // false
    pub color: Color,     // {0.82, 0.86, 0.92}
    pub density: f32,     // 0.03
    pub height: f32,      // 0.0
    pub falloff: f32,     // 0.2
    pub anisotropy: f32,  // 0.6
    pub distance: f32,    // 60.0
    pub ambient: f32,     // 1.0
}
```

`EnvironmentSettings::fog`, applied with `density`, `falloff` and `ambient`
clamped to at least 0, `anisotropy` to [-0.95, 0.95] and `distance` to [1, 5000].

Fog fades what lies behind it toward its colour under the ambient light, in
closed form, and lights scatter in it, so a sunbeam through a hole in a roof
shows as a shaft and a lamp glows through the haze around it; voxel grids and
[smoke](../../particles.md) cast shadows into that scattered light.

| Field | Meaning |
| --- | --- |
| `enabled` | Disabled fog costs nothing. |
| `color` | Scattering albedo: the colour lit fog takes. |
| `density` | Extinction per metre at and below `height`. |
| `height` | World height, in metres, below which the fog is at full density. |
| `falloff` | Per metre above `height`, the exponent by which the density thins. 0 is uniform fog. |
| `anisotropy` | Henyey-Greenstein `g`: positive scatters forward, so shafts glow when looking towards the light. |
| `distance` | Metres the fog reaches from the camera; the sky is fogged over all of it. |
| `ambient` | Scales the ambient light that lights the fog colour, so shadowed fog is not black. |

How it is rendered is in [Rendering](../../rendering.md#fog-passes).

## Clouds

```rust
pub struct Clouds {
    pub enabled: bool,             // false
    pub coverage: f32,             // 0.45
    pub density: f32,              // 1.0
    pub kind: f32,                 // 0.75
    pub bottom: f32,               // 1500.0
    pub thickness: f32,            // 2500.0
    pub erosion: f32,              // 1.0
    pub wind: Vec3,                // {36.0, 1.5, 12.0}
    pub shadow: f32,               // 1.0
    pub shape_scale: f32,          // 6000.0
    pub detail_scale: f32,         // 1500.0
    pub weather_scale: f32,        // 40000.0
    pub extinction: f32,           // 0.06
    pub forward_scattering: f32,   // 0.7
    pub back_scattering: f32,      // -0.25
    pub back_weight: f32,          // 0.3
    pub sun_scale: f32,            // 2.0
    pub ambient_scale: f32,        // 0.7
    pub ambient_dimming: f32,      // 0.4
    pub shadow_extent: f32,        // 4096.0
}
```

`EnvironmentSettings::clouds`, applied with `coverage`, `kind`, `erosion`,
`shadow`, `back_weight` and `ambient_dimming` clamped to [0, 1], `density` to
[0, 10], `bottom` to [0, 20000], `thickness` to [100, 10000], both scatterings
to [-0.95, 0.95], the three scales to at least 10, `shadow_extent` to
[10, 100000] and `extinction`, `sun_scale` and `ambient_scale` to at least 0.
`Environment::clouds` names `kind` as `cloud_type`.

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
| `kind` | 0 is flat stratus, 0.5 stratocumulus, 1 towering cumulus; the default 0.75 is cumulus. A weather map varies it around this value. |
| `bottom` | Metres above the ground where the layer starts. |
| `thickness` | Metres from the bottom of the layer to its top. |
| `erosion` | How strongly small-scale noise eats the cloud edges into wisps. |
| `wind` | Metres per second the clouds drift. The default is faster than real wind at cloud height, so the drift reads from the ground; the vertical part makes them churn and change shape as they go. The renderer advances the drift by each frame's `delta_seconds`, in the editor as well as the game. |
| `shadow` | How dark cloud shadows on the ground are: 0 casts none. |

The rest of the fields are the clouds' look. The defaults are Earth's
fair-weather cumulus, and a game can change them for a different style or
world.

| Field | Meaning |
| --- | --- |
| `shape_scale` | Metres over which the shape noise repeats. Larger gives bigger billows. |
| `detail_scale` | Metres over which the detail noise that erodes the edges repeats. |
| `weather_scale` | Metres the weather map covers, procedural or supplied. Larger spreads the clouds further apart. |
| `extinction` | Extinction per metre at full density. Real clouds are 0.04 to 0.12. |
| `forward_scattering` | Henyey-Greenstein `g` of the forward lobe: the silver lining towards the sun. |
| `back_scattering` | `g` of the backward lobe, so clouds do not look flat with the sun behind the camera. |
| `back_weight` | How much of the phase function is the backward lobe. |
| `sun_scale` | Multiplies the light the sky lights put into the clouds, standing in for the multiple scattering a march this short misses. |
| `ambient_scale` | Multiplies the sky light the clouds receive. |
| `ambient_dimming` | How much a fully covered sky dims the scene's sky ambient light. |
| `shadow_extent` | Metres of ground around the camera the 256x256 cloud shadow map covers. Smaller is sharper, larger reaches further. |

A weather map is a `WeatherImage { key, width, height, pixels }` of RGBA8
texels, repeated over `weather_scale` metres and scrolled with the wind. `key`
identifies the image so the renderer can tell when it changed. Red is where
clouds can form, which `coverage` thresholds, and green varies the cloud type
around `kind`. `set_cloud_weather_map(Some(image))` replaces the procedural
weather map with one the game supplies, and `None` goes back to the procedural
map. It lives only at runtime: `settings()` and scene files do not carry it, so
a game builds it or loads it and sets it on the scene's environment.

How they are rendered is in [Rendering](../../rendering.md#clouds).

## Example

```rust
let mut settings = scene.environment().settings();
settings.background_mode = BackgroundMode::Sky;
settings.sky_model = SkyModel::Physical;
settings.star_energy = 0.5;
settings.ambient_source = AmbientSource::Sky;
settings.ambient_occlusion = true;
settings.exposure_mode = ExposureMode::Auto;
settings.tonemapper = Tonemapper::Aces;
settings.fog = Fog { enabled: true, density: 0.05, height: 2.0, ..Fog::default() };
settings.clouds = Clouds { enabled: true, coverage: 0.6, ..Clouds::default() };
scene.environment_mut().apply_settings(&settings);
```

with the enums and `Fog` and `Clouds` imported from `voxel_engine::document`.

Changing any environment setting drops the denoiser's history limit for that
frame, so the image re-converges rather than smearing.

See also: [Scene](scene.md), [Light](light.md),
[Rendering](../../rendering.md).
