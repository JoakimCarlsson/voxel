# Scene debug

```cpp
#include <voxel/scene_debug.hpp>
```

Helpers that fill a [Scene](scene.md) with test bodies. They live in the engine
so tools and the benchmark share them; a game spawns its own bodies.

## `CrateSpawn`

| Field | Default | Meaning |
| --- | --- | --- |
| `Vec3 base` | `{0, 4, 0}` | World position of the first crate, or of the bottom row's centre in the pyramid. |
| `float half_extent` | `0.15` | Half the edge length of each cube, in metres. |
| `MaterialId material` | first wood material | Material of every voxel. |
| `std::uint32_t count` | `1` | Crates in the vertical stack, or crates along the pyramid's bottom row. |

## Functions

```cpp
std::vector<RigidBodyHandle> spawn_debug_crates(Scene& scene, const CrateSpawn& spawn);
std::vector<RigidBodyHandle> spawn_debug_crate_pyramid(Scene& scene, const CrateSpawn& spawn);
void destroy_debug_crate(Scene& scene, RigidBodyHandle handle);
```

`spawn_debug_crates` stacks `count` crates one above another and
`spawn_debug_crate_pyramid` builds a pyramid in the XY plane with `count`
crates on the bottom row, each a real voxel grid with a matching box collider and
dynamic rigid body, and both return the body handles. `destroy_debug_crate`
calls `Scene::destroy_rigid_body` on a handle that still exists, which is
immediate and so is for setup and teardown, not for use during a frame.

See also: [Scene](scene.md), [Physics world](../physics/physics-world.md),
[Voxel grid](../voxel/voxel-grid.md).
