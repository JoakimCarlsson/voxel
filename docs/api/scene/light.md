# Lights

```rust
use voxel_engine::prelude::{Light, LightKind};
```

Three light types share one `Light` struct holding what every light has. The
[Scene](scene.md) keeps each kind in its own storage, so a handle is looked up
with its `LightKind` and no runtime type check is needed. A setting that does not
belong to the light's kind is kept but ignored when the frame is built.

Every light casts a traced soft shadow by default. Shadow softness comes from
the light's size: `angular_size` for a directional light, `size` for a point or
spot light. A size of zero gives a hard shadow.

Lights are created with `Scene::create_light(kind, entity)` or
`create_light_on_new_entity(kind)`, with `kind` one of
`LightKind::Directional`, `LightKind::Point` and `LightKind::Spot`, and reached
with `Scene::light(kind, handle)` and `light_mut`.

## Shared members

| Member | Default | Notes |
| --- | --- | --- |
| `enabled: bool` | `true` | A disabled light is skipped entirely and costs nothing. |
| `shadow: bool` | `true` | When false the light still shades but traces no shadow ray. |
| `color: Color` | white | Linear RGB, `voxel_engine::render::Color`. |
| `fn set_energy(&mut self, f32)` | `1` | Clamped to at least 0. See the note on units below. |
| `transform: Transform` | identity | The global transform. Overwritten from the entity whenever the entity moves; position a light by moving its entity. |
| `fn set_direction(&mut self, world_direction: Vec3)` | `-Z` | Rebuilds the basis so the light travels along this direction. Keeps the origin. Normalizes internally. |

Getters: `kind()`, `energy()`. The position of a point or spot light is
`transform.origin`.

`direction` is `-transform.basis.z`, the direction light travels along, so a sun
pointing down is `{0, -1, 0}`. A fresh light shines down -Z.

### Energy units

Units are artistic rather than physical. GPU radiance is
`color * energy * pi`, so a directional light at energy 1 dominates the sky
ambient. Useful values are usually below 1 rather than the large numbers a
physical-units renderer would need. Tune with
[`SceneEnvironment::set_exposure`](environment.md).

## Directional light

An infinitely distant light. Position is ignored; only the direction matters.

| Member | Default | Notes |
| --- | --- | --- |
| `fn set_angular_size(&mut self, degrees: f32)` | `1` | Apparent disc diameter, clamped to [0, 90]. Widens the penumbra and the sun disc drawn in the sky. |
| `sky_mode: SkyMode` | `LightAndSky` | |
| `cloud_shadow: bool` | `true` | Whether the light may cast [cloud](environment.md#clouds) shadows. Of the lights that may, the brightest scene-lighting sky light does. Turn it off on a moon to keep its clouds from shading the ground at night. The `voxel.directional_light` component's `cloud_shadow` property sets it. |

| `SkyMode` | Effect |
| --- | --- |
| `LightAndSky` | Lights the scene and draws a disc in the sky. Default. |
| `LightOnly` | Lights the scene, draws no disc. |
| `SkyOnly` | Draws a disc, does not light the scene. |

`SkyMode` is `voxel_scene::SkyMode`. Under the
[physical sky](environment.md#sky), a light whose sky mode includes the sky also
lights the sky, and reaches the scene attenuated by the air; below the horizon
it lights nothing. With [clouds](environment.md#clouds) enabled, the brightest
such light that allows it is also shaded by them. Its own colour and energy are
unchanged, so a game can move it without undoing the attenuation.

## Point light

An omnidirectional light at its position.

| Member | Default | Notes |
| --- | --- | --- |
| `fn set_range(&mut self, meters: f32)` | `5` | Clamped to [0.001, 4096]. Beyond it the light contributes nothing and is culled before tracing. |
| `fn set_size(&mut self, meters: f32)` | `0` | Emitter radius, clamped to [0, 100]. Larger means softer shadows. Shadow rays end twice this far short of the light, so a light may sit inside the voxels of its own lamp when they lie within twice its size. |

## Spot light

A cone from its position along its direction.

| Member | Default | Notes |
| --- | --- | --- |
| `fn set_range(&mut self, meters: f32)` | `5` | As a point light. |
| `fn set_size(&mut self, meters: f32)` | `0` | As a point light. |
| `fn set_angle(&mut self, degrees: f32)` | `45` | Half-angle from the axis to the cone edge, clamped to [0.5, 89.9]. |
| `fn set_angle_blend(&mut self, blend: f32)` | `1` | Fraction of the cone that fades, clamped to [0, 1]. 0 is a hard edge, 1 fades from the axis. |

Getters: `angular_size`, `range`, `size`, `angle`, `angle_blend`. Falloff uses
the windowed inverse square; the cone ramps between `angle * (1 - blend)` and
`angle`.

## Example

```rust
use voxel_engine::render::Color;

let sun = scene.create_light_on_new_entity(LightKind::Directional)?;
if let Some(light) = scene.light_mut(LightKind::Directional, sun) {
    light.set_direction(Vec3::new(0.6, -0.45, 0.65));
    light.color = Color::new(1.0, 0.96, 0.9);
    light.set_energy(0.6);
    light.set_angular_size(1.5);
}

let lamp = scene.create_light_on_new_entity(LightKind::Point)?;
let lamp_entity = scene.light_entity(LightKind::Point, lamp);
scene.set_entity_transform(lamp_entity, Transform::new(Basis::IDENTITY, Vec3::new(1.25, 0.45, 0.7)))?;
if let Some(light) = scene.light_mut(LightKind::Point, lamp) {
    light.color = Color::new(1.0, 0.6, 0.3);
    light.set_energy(0.25);
    light.set_range(2.5);
    light.set_size(0.05);
}
```

## A day and night cycle

The engine ships no cycle. It is game code in `App::update`: rotate the
directional light and animate the environment.

```rust
fn update(&mut self, context: &mut AppContext<'_>, frame: &FrameInfo) -> EngineResult {
    let angle = frame.elapsed_seconds as f32 * 0.1;
    if let Some(sun) = context.scene.light_mut(LightKind::Directional, self.sun) {
        sun.set_direction(Vec3::new(angle.cos(), -0.45, angle.sin()));
    }
    Ok(())
}
```

Moving a light drops the denoiser's history limit for that frame, so the image
re-converges instead of smearing.

See also: [Scene](scene.md), [Environment](environment.md),
[Math](../core/math.md).
