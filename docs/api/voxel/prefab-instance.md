# Prefab instance

```cpp
#include <voxel/prefab_instance.hpp>
```

Turns a [Prefab](prefab.md) into live scene objects, and records what it
created so the instance can be removed again.

This is the one part of the asset system that touches `Scene`, so it lives in
the scene layer rather than beside the readers. See
[Architecture](../../architecture.md).

## Instantiating

```cpp
[[nodiscard]] PrefabInstance
instantiate_prefab(Scene& scene, AssetLibrary& assets, const Prefab& prefab,
                   const PrefabInstanceConfig& config);

void destroy_prefab_instance(Scene& scene, const PrefabInstance& instance);
```

`instantiate_prefab` walks the prefab's nodes once, front to back, accumulating
`world = parent * node.transform` with `config.transform` standing in for a
root's parent. It needs the `AssetLibrary` to resolve `.vox` files and nested
prefabs.

| Node kind | What it creates |
| --- | --- |
| `Group` | Nothing. |
| `Vox` with `body == None` | A voxel grid, painted and posed. |
| `Vox` with `body == Static` or `Dynamic` | A voxel body, and the grid it owns is painted and posed. |
| `Light` | A directional, point or spot light. |
| `Location` | An entry in `locations`, nothing in the scene. |
| `Instance` | The referenced prefab, recursively, appended into the same result. |

Throws `std::runtime_error` when a `.vox` file has no object of the requested
name, when a referenced file cannot be read, or when prefabs nest more than 32
deep. A prefab that instances itself is rejected by the
[Asset library](../asset-library.md).

## Types

| Type | Fields |
| --- | --- |
| `PrefabInstanceConfig` | `Transform transform` — where the instance goes. |
| | `bool activate_camera` — when set, a `Camera` node marked `current` becomes the scene's current camera. The editor leaves it false so a Camera node cannot hijack the editor viewport. |
| `PrefabLocation` | `std::string name`, `Transform transform` (world space) |
| `PrefabInstance` | `std::vector` of `VoxelGridHandle grids`, `VoxelBodyHandle bodies`, `DirectionalLightHandle directional_lights`, `PointLightHandle point_lights`, `SpotLightHandle spot_lights`, `CameraHandle cameras`, and `PrefabLocation locations` |

## A PrefabInstance is a record, not a guarantee

It lists what instantiation created. It does not track what is still alive.
Destruction can remove a dynamic body and replace it with several new ones
during a step, as described in [Voxel body](voxel-body.md), so handles in an
instance can go stale and the mapping from prefab node to body is not permanent.

`destroy_prefab_instance` therefore checks every handle with `has_voxel_body`,
`has_voxel_grid` and the light equivalents before destroying it, and is safe to
call twice. A game that needs to follow a specific part after damage should read
the scene rather than trust the record.

## Cost

Every instance is its own set of grids, each with its own copy of the voxel
bytes and its own 256-entry palette; the renderer does not share voxel data
between grids. Instances are cheap to move — that only rewrites the grid table —
but adding or removing one repacks every grid, as described in
[Rendering](../../rendering.md).

## Example

```cpp
voxel::AssetLibrary assets{"assets"};

voxel::PrefabInstanceConfig config{};
config.transform.origin = voxel::Vec3{7.5F, 0.0F, -1.0F};

const voxel::PrefabInstance cabin = voxel::instantiate_prefab(
    scene, assets, assets.prefab("prefab/cabin.fab"), config);

for (const voxel::PrefabLocation& location : cabin.locations) {
    if (location.name == "entrance") {
        spawn_at(location.transform.origin);
    }
}
```

That places a cabin 7.5 m along +X and reads back the world transform of the
named location the prefab carries.

See also: [Prefab](prefab.md), [Asset library](../asset-library.md),
[Scene](../scene/scene.md), [Voxel body](voxel-body.md),
[Light](../scene/light.md).
