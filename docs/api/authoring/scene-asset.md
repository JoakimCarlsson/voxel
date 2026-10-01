# Scene and prefab assets

```cpp
#include <voxel/scene_asset.hpp>
```

A scene and a prefab share the [entity document](entity-document.md) record
model and differ in role: a scene is a level with its own settings, a prefab is
a reusable hierarchy instantiated into scenes and other prefabs.

## `EnvironmentSettings`

Plain data mirroring [`Environment`](../scene/environment.md):
`background_mode`, `background`, `sky_model`, `sky_top`, `sky_horizon`,
`sky_ground`, `sky_energy`, `sky_haze`, `star_energy`, `star_axis`,
`star_rotation`,
`ambient_source`, `ambient`, `ambient_energy`,
`ambient_occlusion`, `ambient_occlusion_distance`,
`ambient_occlusion_intensity`, `soft_shadows_enabled`, `shadow_softness`,
`taa_enabled`, `taa_history_weight`, `bloom_enabled`, `bloom_threshold`,
`bloom_intensity`, `exposure`, `exposure_mode`, `auto_exposure`, an
[`AutoExposure`](../scene/environment.md#exposure-and-tonemapping),
`tonemapper`, `fog`, a [`Fog`](../scene/environment.md#fog), and `clouds`, a
[`Clouds`](../scene/environment.md#clouds), and `atmosphere`, an
[`Atmosphere`](../scene/environment.md#atmosphere). The cloud weather map is
runtime only and is not part of the settings.

| Function | Notes |
| --- | --- |
| `void apply_environment(const EnvironmentSettings& settings, Environment& environment)` | |
| `EnvironmentSettings environment_settings(const Environment& environment)` | |

## `SceneSettings`

| Member | Notes |
| --- | --- |
| `EnvironmentSettings environment` | |
| `AudioEnvironment acoustics` | The scene's default [acoustics](../audio/audio-zone.md), what `AudioWorld::set_default_environment` takes. |
| `PhysicsSettings physics` | The scene's [physics](../physics/physics-world.md) settings: gravity, fixed step, substeps, contact softness, sleeping and continuous collision. Worker threads, SIMD lanes and contact recycling stay a runtime choice and are not saved. |
| `DestructionSettings destruction` | The engine-level [voxel destruction](../voxel/voxel-body.md) settings. |
| `Guid starting_camera` | The entity whose camera becomes current, or the invalid id. |
| `bool same_physics(const PhysicsSettings&) const noexcept` | Compares only the saved physics fields. `operator==` uses it, so the runtime choices never make a scene look modified. |

## Assets

| Type | Members |
| --- | --- |
| `SceneAsset` | `Guid id`, `EntityDocument content`, `SceneSettings settings`. |
| `PrefabAsset` | `Guid id`, `EntityDocument content`. |
| `UiAsset` | `Guid id`, `EntityDocument content`. A `.ui` document; see [the interface page](../../ui.md). |

The `id` comes from the asset's [`.meta` sidecar](asset-meta.md), not from the
document body, so moving a file never changes its identity.

See also: [Document files](document-file.md),
[Scene runtime](../scene/scene-runtime.md).
