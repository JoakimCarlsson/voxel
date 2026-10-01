# World volume

```cpp
#include <voxel/world_volume.hpp>
```

The settings of the dense occupancy volume the renderer traces shadows and
reflections through, reached with `scene.world_volume()` and mutated in place
the way `Scene::environment()` is. Its contents are rebuilt by the renderer
from the scene's grids; this type only says where it sits and how large it is.
See [Rendering](../../rendering.md).

## `WorldVolume`

| Member | Default | Meaning |
| --- | --- | --- |
| `static constexpr std::uint32_t alignment` | `8` | Every axis is a multiple of this many cells. |
| `static constexpr std::uint32_t max_dim` | `1024` | Most cells on one axis. |
| `void set_enabled(bool)`, `bool enabled() const` | `true` | A disabled volume is not built. |
| `void set_origin(Vec3)`, `Vec3 origin() const` | `{-12.8, -1.6, -12.8}` | World position of the volume's minimum corner, in metres. |
| `void set_size(Vec3)` | | Takes metres. Each axis is divided by `VoxelGrid::voxel_size_meters`, raised to at least `alignment`, rounded up to a multiple of it and clamped to `max_dim`. |
| `Vec3 size() const` | `{25.6, 6.4, 25.6}` | The size in metres that the current cell counts cover, so it may differ from what `set_size` was given. |
| `WorldVolumeDims dims() const` | `{256, 64, 256}` | Cells on each axis. |

`WorldVolumeDims` holds `std::uint32_t x`, `y` and `z`. Anything outside the
volume casts no shadow and shows in no reflection, so a scene larger than the
default sets origin and size to cover its grids.

See also: [Scene](scene.md), [Voxel grid](../voxel/voxel-grid.md),
[Weather](weather.md).
