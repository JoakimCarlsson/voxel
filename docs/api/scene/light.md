# Lights

```cpp
#include <voxel/light.hpp>
```

Three light types share a `Light` base holding what every light has. Each type
lives in its own storage in the [Scene](scene.md), so accessors and handles are
typed and no runtime type check is needed.

Every light casts a traced soft shadow by default. Shadow softness comes from
the light's size: `angular_size` for a directional light, `size` for a point or
spot light. A size of zero gives a hard shadow.

Lights are created with `Scene::create_directional_light`,
`create_point_light` and `create_spot_light`.

## Shared members

| Method | Default | Notes |
| --- | --- | --- |
| `void set_enabled(bool)` | `true` | A disabled light is skipped entirely and costs nothing. |
| `void set_shadow_enabled(bool)` | `true` | When false the light still shades but traces no shadow ray. |
| `void set_color(Color)` | white | Linear RGB. |
| `void set_energy(float)` | `1` | Clamped to at least 0. See the note on units below. |
| `void set_transform(const Transform&)` | identity | |
| `void set_position(Vec3)` | origin | Used by point and spot lights. |
| `void set_direction(Vec3 world_direction)` | `-Z` | Rebuilds the basis so the light travels along this direction. Keeps the origin. Normalizes internally. |
| `void look_at(Vec3 target, Vec3 up = world_up)` | | Rotates in place to face the target. |
| `void look_at_from(Vec3 position, Vec3 target, Vec3 up = world_up)` | | Sets position and orientation. |

Getters: `enabled`, `shadow_enabled`, `color`, `energy`, `transform`,
`position`, `direction`.

`direction()` is `-basis.z`, the direction light travels along, so a sun
pointing down is `{0, -1, 0}`. A fresh light shines down -Z.

### Energy units

Units are artistic rather than physical. GPU radiance is
`color * energy * pi`, so a directional light at energy 1 dominates the sky
ambient. Useful values are usually below 1 rather than the large numbers a
physical-units renderer would need. Tune with
[`Environment::set_exposure`](environment.md).

## `DirectionalLight`

An infinitely distant light. Position is ignored; only the direction matters.

| Method | Default | Notes |
| --- | --- | --- |
| `void set_angular_size(float degrees)` | `1` | Apparent disc diameter, clamped to [0, 90]. Widens the penumbra and the sun disc drawn in the sky. |
| `void set_sky_mode(SkyMode)` | `LightAndSky` | |
| `void set_cloud_shadow_enabled(bool)` | `true` | Whether the light may cast [cloud](environment.md#clouds) shadows. Of the lights that may, the brightest scene-lighting sky light does. Turn it off on a moon to keep its clouds from shading the ground at night. The `voxel.directional_light` component's `cloud_shadow` property sets it. |

| `SkyMode` | Effect |
| --- | --- |
| `LightAndSky` | Lights the scene and draws a disc in the sky. Default. |
| `LightOnly` | Lights the scene, draws no disc. |
| `SkyOnly` | Draws a disc, does not light the scene. |

Under the [physical sky](environment.md#sky), a light whose sky mode includes
the sky also lights the sky, and reaches the scene attenuated by the air; below
the horizon it lights nothing. With [clouds](environment.md#clouds) enabled,
the brightest such light that allows it is also shaded by them. Its own colour and energy are unchanged, so a
game can move it without undoing the attenuation.

## `PointLight`

An omnidirectional light at `position`.

| Method | Default | Notes |
| --- | --- | --- |
| `void set_range(float meters)` | `5` | Clamped to [0.001, 4096]. Beyond it the light contributes nothing and is culled before tracing. |
| `void set_size(float meters)` | `0` | Emitter radius, clamped to [0, 100]. Larger means softer shadows. |

## `SpotLight`

A cone from `position` along `direction`.

| Method | Default | Notes |
| --- | --- | --- |
| `void set_range(float meters)` | `5` | As `PointLight`. |
| `void set_size(float meters)` | `0` | As `PointLight`. |
| `void set_angle(float degrees)` | `45` | Half-angle from the axis to the cone edge, clamped to [0.5, 89.9]. |
| `void set_angle_blend(float)` | `1` | Fraction of the cone that fades, clamped to [0, 1]. 0 is a hard edge, 1 fades from the axis. |

Falloff uses the windowed inverse square described in
[Conventions](../../conventions.md); the cone ramps between
`angle * (1 - blend)` and `angle`.

## Example

```cpp
const voxel::DirectionalLightHandle sun_handle =
    scene.create_directional_light();
voxel::DirectionalLight& sun = scene.directional_light(sun_handle);
sun.set_direction(voxel::Vec3{0.6F, -0.45F, 0.65F});
sun.set_color(voxel::Color{1.0F, 0.96F, 0.9F});
sun.set_energy(0.6F);
sun.set_angular_size(1.5F);

const voxel::PointLightHandle point_handle = scene.create_point_light();
voxel::PointLight& point = scene.point_light(point_handle);
point.set_position(voxel::Vec3{1.25F, 0.45F, 0.7F});
point.set_color(voxel::Color{1.0F, 0.6F, 0.3F});
point.set_energy(0.25F);
point.set_range(2.5F);
point.set_size(0.05F);
```

## A day and night cycle

The engine ships no cycle. It is game code in `App::update`: rotate the
directional light and animate the environment.

```cpp
void update(voxel::Scene& scene, const voxel::FrameInfo& frame) override {
    const float angle = static_cast<float>(frame.elapsed_seconds) * 0.1F;
    scene.directional_light(sun_).set_direction(
        voxel::Vec3{std::cos(angle), -0.45F, std::sin(angle)});
}
```

Moving a light drops the denoiser's history limit for that frame, so the image
re-converges instead of smearing.

See also: [Scene](scene.md), [Environment](environment.md),
[Math](../core/math.md), [Conventions](../../conventions.md).
