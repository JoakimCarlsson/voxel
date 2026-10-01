# Component adapter

```cpp
#include <voxel/component_adapter.hpp>
```

How one engine component type becomes runtime state. Registering an adapter is
what makes a component realisable, so [realisation](../scene/scene-realization.md)
and the editor preview carry no per-type switches.

A component type with no adapter is authored data: the runtime treats it as a
[behaviour](../scene/behavior.md) record and looks for a factory instead.

## `ComponentContext`

| Member | Notes |
| --- | --- |
| `Scene& scene` | |
| `AssetLibrary& assets` | |
| `EntityHandle entity` | The owning entity, already created. |
| `const EntityRecord& owner` | The whole record, so an adapter can see its siblings. |
| `const ComponentRecord& record` | With prefab overrides already applied. |

## `ComponentAdapter`

| Method | Notes |
| --- | --- |
| `void create(const ComponentContext& context) const` | Creates the runtime object. May throw; the failing operation is rolled back. |
| `void apply(const ComponentContext& context) const` | Pushes changed property values onto an existing runtime object. Used by the editor preview for live edits. |
| `void remove(Scene& scene, EntityHandle entity) const` | |
| `std::optional<Aabb> local_bounds(AssetLibrary& assets, const ComponentRecord& record) const` | Optional. Used for picking, framing and selection boxes. Returns `std::nullopt` by default. |

`voxel.model` and `voxel.body` cooperate through `owner`: with a body present the
model adapter creates nothing, because the body owns the one grid; without it
the model owns a bare grid.

See also: [Component types](component-type.md),
[Scene realisation](../scene/scene-realization.md).
