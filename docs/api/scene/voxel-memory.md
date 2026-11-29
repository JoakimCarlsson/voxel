# Voxel memory

```rust
use voxel_engine::render::VoxelMemory;
```

How full the GPU buffer holding the voxels of every drawn grid is, reached with
`scene.voxel_memory()`. The renderer keeps the voxels and occupancy bits of all
grids in one storage buffer, and a GPU binds a storage buffer only up to a
fixed size, often a little under 2 GiB. A game that streams or generates large
worlds reads this to budget its grids. See [Rendering](../../rendering.md).

## `VoxelMemory`

`VoxelMemory` is `voxel_render::frame::VoxelMemory`, a plain `Copy` struct with
public fields, all zero by default.

| Field | Meaning |
| --- | --- |
| `used_bytes: u64` | Bytes of the buffer in use: up to the end of the last grid, so holes left by grids that went away count until a later grid fills them. |
| `limit_bytes: u64` | The most bytes the buffer may hold on this GPU: the smaller of the device's largest storage binding and largest buffer, rounded down to a multiple of 4. Zero before the first frame is drawn. |
| `needed_bytes: u64` | `used_bytes` plus the bytes of the grids that were left out. |
| `refused_grids: u32` | Grids of the last frame that did not fit and were not drawn. |

| Method | Notes |
| --- | --- |
| `const fn free_bytes(&self) -> u64` | `limit_bytes - used_bytes`, never below zero. |

A grid takes one byte per voxel, rounded up to a multiple of 4, plus one bit per
4x4x4 brick and one per 16x16x16 block, each rounded up to 4 bytes. A grid of
256 x 256 x 256 voxels takes about 16 MiB.

## On `Scene`

| Method | Notes |
| --- | --- |
| `fn voxel_memory(&self) -> VoxelMemory` | The state after the last frame drawn. All zero until a frame was drawn. |
| `fn set_voxel_memory(&mut self, VoxelMemory)` | Called by the engine's frame loop after each draw. A game does not call it. |

The value describes the frame before the one being updated, since the renderer
uploads grids when it draws.

## Over the limit

A grid that fits neither a free range nor the room left below the limit is not
uploaded: it is not drawn, casts no shadow and shows in no reflection. It stays
in the scene, with its physics. Grids already in the buffer are untouched. The
renderer tries the grid again every frame and draws it once enough room is
freed, by destroying or shrinking other grids. The renderer writes one message
to the standard error when grids start being left out, naming the bytes needed
and the limit, and another the next time that happens after every grid fitted
again.

```rust
let memory = scene.voxel_memory();
let cost = u64::from(dims.x) * u64::from(dims.y) * u64::from(dims.z);
if memory.limit_bytes > 0 && cost + cost / 64 > memory.free_bytes() {
    unload_far_chunks(scene);
}
```

See also: [Scene](scene.md), [Voxel grid](../voxel/voxel-grid.md),
[World volume](world-volume.md).
