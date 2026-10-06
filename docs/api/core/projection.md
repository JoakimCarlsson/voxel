# Projection

```rust
use voxel_engine::math::projection::{self, ClipRange};
use voxel_engine::math::{Mat4, Vec3};
```

Projection matrices and the queries needed to recover the parameters that built
them. There is no projection type: a projection is a [`Mat4`](math.md) and
`voxel_math::projection` is a set of free functions over it.

The matrices are OpenGL-style clip space with NDC z in [-1, 1].
`vulkan_depth_correction`, the clip-space fix-up that flips Y and remaps depth
to [0, 1], is applied once when the render frame is built and is not part of
the projection; the renderer turns Y back up for wgpu's clip space. That keeps
the projection maths testable without a graphics device.

Most games never build one directly. The camera builds it from its settings
and an aspect ratio, and exposes it as `projection_matrix(aspect)`; see
[Camera](../scene/camera.md).

## `ClipRange`

```rust
pub struct ClipRange { pub z_near: f32, pub z_far: f32 }
```

Near and far distances in metres. A struct so the two cannot be swapped at a
call site. A camera defaults to `0.05` and `4000`.

## Construction

| Function | Notes |
| --- | --- |
| `perspective(fov_y_degrees: f32, aspect: f32, clip: ClipRange) -> Mat4` | Vertical field of view in degrees. |
| `orthographic(size: f32, aspect: f32, clip: ClipRange) -> Mat4` | `size` is the vertical extent in metres. |
| `vulkan_depth_correction() -> Mat4` | Flips Y and remaps depth to [0, 1]; multiplied on the left of the projection. |

## Queries

All take `&Mat4`, recover their result from the matrix entries, and so hold for
any projection however it was made.

| Function | Returns |
| --- | --- |
| `is_orthographic` | True when the matrix has no perspective divide. |
| `z_near`, `z_far` | The clip distances. |
| `aspect` | Width over height. |
| `fov_y_degrees` | 0 for an orthographic projection. |
| `viewport_half_extents` | `[f32; 2]`: half width and height of the near plane, which is what ray generation needs. |

## Operations

| Function | Notes |
| --- | --- |
| `xform(&Mat4, Vec3) -> Vec3` | Projects a view-space point, with the perspective divide. |

Inverse and product are the `Mat4` methods `inverse()` and `mul()`.

## Example

```rust
let projection = projection::perspective(60.0, 16.0 / 9.0, ClipRange { z_near: 0.05, z_far: 100.0 });

let half = projection::viewport_half_extents(&projection);
let ndc = projection::xform(&projection, Vec3::new(0.0, 0.0, -1.0));
```

See also: [Math](math.md), [Camera](../scene/camera.md),
[Rendering](../../rendering.md).
