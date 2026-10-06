# Scene and prefab assets

```rust
use voxel_document::{EntityAsset, SceneAsset, SceneSettings};
```

A scene and a prefab share the [entity document](entity-document.md) record
model and differ in role: a scene is a level with its own settings, a prefab is
a reusable hierarchy instantiated into scenes and other prefabs.

## `EnvironmentSettings`

Plain data mirroring [`Environment`](../scene/environment.md):
`background_mode`, `background`, `sky_model`, `sky_top`, `sky_horizon`,
`sky_ground`, `sky_energy`, `sky_haze`, `star_energy`, `star_axis`,
`star_rotation`, `ambient_source`, `ambient`, `ambient_energy`,
`ambient_occlusion`, `ambient_occlusion_distance`,
`ambient_occlusion_intensity`, `soft_shadows_enabled`, `shadow_softness`,
`taa_enabled`, `taa_history_weight`, `bloom_enabled`, `bloom_threshold`,
`bloom_intensity`, `exposure`, `exposure_mode`, `auto_exposure`, an
[`AutoExposure`](../scene/environment.md#exposure-and-tonemapping),
`tonemapper`, `depth_of_field`, a
[`DepthOfField`](../scene/environment.md#depth-of-field-and-motion-blur),
`motion_blur`, a
[`MotionBlur`](../scene/environment.md#depth-of-field-and-motion-blur), `fog`,
a [`Fog`](../scene/environment.md#fog), `clouds`, a
[`Clouds`](../scene/environment.md#clouds), and `atmosphere`, an
[`Atmosphere`](../scene/environment.md#atmosphere). The cloud weather map is
runtime only and is not part of the settings.

| Function | Notes |
| --- | --- |
| `SceneEnvironment::apply_settings(&EnvironmentSettings)` | Takes every setting, applying the limit of each. Reached with `scene.environment_mut()`. |
| `SceneEnvironment::settings() -> EnvironmentSettings` | |

## `SceneSettings`

| Field | Notes |
| --- | --- |
| `environment: EnvironmentSettings` | |
| `acoustics: Acoustics` | The scene's default [acoustics](../audio/audio-zone.md): reverb send, decay and damping, high-frequency damping and ambient gain, what `AudioWorld::set_default_environment` takes. |
| `physics: PhysicsSettings` | The scene's [physics](../physics/physics-world.md) settings: gravity, fixed step, substeps, contact softness, sleeping and continuous collision. Worker threads and SIMD lanes stay a runtime choice and are not saved. |
| `destruction: DestructionSettings` | The engine-level [voxel destruction](../voxel/voxel-body.md) settings. |
| `starting_camera: Guid` | The entity whose camera becomes current, or the invalid id. |

`SceneSettings` derives `PartialEq`, so a document compares its settings against
what was saved to decide whether it is modified.

## Assets

| Type | Fields |
| --- | --- |
| `SceneAsset` | `id: Guid`, `content: EntityDocument`, `settings: SceneSettings`. |
| `EntityAsset` | `id: Guid`, `content: EntityDocument`. A prefab or a `.ui` document; see [the interface page](../../ui.md). |

The `id` comes from the asset's [`.meta` sidecar](asset-meta.md), not from the
document body, so moving a file never changes its identity.

See also: [Document files](document-file.md),
[Scene runtime](../scene/scene-runtime.md).
