# Scene realisation

```cpp
#include <voxel/scene_realization.hpp>
```

Turns [authored records](../authoring/entity-document.md) into runtime objects
through the typed [`Scene`](scene.md) API. It is the single path used by both
the editor preview and the game, so the two can never drift.

## Configuration

| `RealizeConfig` member | Notes |
| --- | --- |
| `std::string name` | Name of the created root entity. |
| `Transform transform` | Placement of that root. |
| `EntityHandle parent` | |
| `bool create_root` | False loads a document directly under `parent`, which is what a scene does. |
| `bool activate_camera` | Honours a camera component's `current` flag. |

`RealizeInput` bundles the `Scene`, the `AssetLibrary` and the
`ComponentRegistry`.

## Result

| `Realization` member | Notes |
| --- | --- |
| `EntityHandle root` | Invalid when `create_root` was false. |
| `std::vector<RealizedEntity> entities` | Each carries the instance chain, the authored id and the handle. |
| `std::vector<RealizedBehavior> behaviors` | Component records with no adapter, for the [runtime](scene-runtime.md) to construct. |
| `std::vector<CameraHandle> cameras` | |
| `std::vector<std::string> diagnostics` | Unavailable component types and unresolved references. |

## Functions

| Function | Notes |
| --- | --- |
| `Realization realize_document(input, document, config)` | Creates entities in tree order, applies groups and activation, creates components through registered adapters, then realises prefab instances recursively with their overrides applied. |
| `Realization realize_scene(input, asset)` | Applies the scene's environment, destruction settings and starting camera, then realises its document with no root. |
| `void destroy_realization(Scene& scene, const Realization& realization)` | |
| `EntityHandle realized_entity(realization, instances, entity)` | |
| `EntityHandle resolve_entity_reference(realization, context, reference)` | Appends the reference's own chain to the context chain, so two instances of one prefab resolve to their own entities. |

Every entity created by one call is tracked. If an asset is missing or a
component fails, the whole operation is rolled back and the exception
propagates: the scene is left exactly as it was.

## Voxel ownership transitions

| Function | Notes |
| --- | --- |
| `void attach_voxel_body(Scene& scene, EntityHandle entity, const VoxelBodyConfig& config)` | Copies the cells and palette of an existing bare grid into the body's grid and destroys the old one. |
| `void detach_voxel_body(Scene& scene, EntityHandle entity)` | The reverse. |

No transition creates a second grid, and neither promises stable backend
handles across the change.

See also: [Scene runtime](scene-runtime.md),
[Component adapter](../authoring/component-adapter.md).
