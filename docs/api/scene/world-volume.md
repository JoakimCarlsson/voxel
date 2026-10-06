# World volume

```rust
use voxel_engine::render::WorldVolume;
use voxel_stage::environment::{set_volume_size, volume_extent};
```

The settings of the dense occupancy volume the renderer traces shadows and
reflections through, reached with `scene.world_volume()` and
`scene.world_volume_mut()` the way `Scene::environment_mut()` is. Its contents
are rebuilt by the renderer from the scene's grids; this type only says where it
sits and how large it is. See [Rendering](../../rendering.md).

## `WorldVolume`

`WorldVolume` is `voxel_render::frame::WorldVolume`, a plain struct with public
fields.

| Field | Default | Meaning |
| --- | --- | --- |
| `enabled: bool` | `true` | A disabled volume is not built. |
| `origin: Vec3` | `{-12.8, -1.6, -12.8}` | World position of the volume's minimum corner, in metres. |
| `dims: WorldVolumeDims` | `{256, 64, 256}` | Cells on each axis. |

`WorldVolumeDims` holds `x`, `y` and `z` as `u32`. A cell is
`voxel_grid::VOXEL_SIZE_METERS` (0.1 m) on a side, so the default covers
25.6 m by 6.4 m by 25.6 m. Every axis is a multiple of 8 cells and at most 1024.

To size the volume in metres, use the helpers in `voxel_stage::environment`:

| Function | Notes |
| --- | --- |
| `fn set_volume_size(&mut WorldVolume, size: Vec3)` | Takes metres. Each axis is divided by the voxel size, raised to at least 8 cells, rounded up to a multiple of 8 and clamped to 1024. |
| `fn volume_extent(&WorldVolume) -> Vec3` | The size in metres that the current cell counts cover, so it may differ from what `set_volume_size` was given. |

`voxel_scene::volume_dims(size)` and `volume_size(dims)` are the same
conversions on plain arrays. Writing `dims` directly skips the alignment, so
prefer `set_volume_size`.

Anything outside the volume casts no shadow and shows in no reflection, so a
scene larger than the default sets origin and size to cover its grids.

```rust
let volume = scene.world_volume_mut();
volume.origin = Vec3::new(-64.0, -2.0, -64.0);
set_volume_size(volume, Vec3::new(128.0, 32.0, 128.0));
```

See also: [Scene](scene.md), [Voxel grid](../voxel/voxel-grid.md),
[Weather](weather.md).
