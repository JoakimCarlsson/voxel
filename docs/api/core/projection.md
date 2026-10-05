# Projection

```cpp
#include <voxel/projection.hpp>
```

A projection matrix with the queries needed to recover the parameters that
built it.

`Projection` is deliberately API-agnostic: it produces OpenGL-style clip space
with NDC z in [-1, 1]. The clip-space fix-up, which flips Y, reverses Z and
remaps depth to [0, 1], is applied once when the render frame is built and is
not part of this type; the renderer turns Y back up for wgpu's clip space. That keeps the projection maths testable without a graphics device.

Most games never construct one directly. [`Camera::projection`](../scene/camera.md)
builds it from the camera and an aspect ratio.

## Construction

| Method | Notes |
| --- | --- |
| `Projection()` | Identity. `constexpr`. |
| `static Projection perspective(float fov_y_degrees, float aspect, ClipRange clip)` | Vertical field of view in degrees. |
| `static Projection orthographic(float size, float aspect, ClipRange clip)` | `size` is the vertical extent in metres. |
| `static Projection from_matrix(const Mat4&)` | `constexpr`. Wraps an existing matrix. |

## Queries

| Method | Returns |
| --- | --- |
| `const Mat4& matrix() const noexcept` | The underlying matrix. |
| `bool is_orthographic() const noexcept` | |
| `float z_near() const noexcept`, `float z_far() const noexcept` | Recovered from the matrix, so they hold for any projection, including one built with `from_matrix`. |
| `float aspect() const noexcept` | |
| `float fov_y_degrees() const noexcept` | 0 for an orthographic projection. |
| `Vec2 viewport_half_extents() const noexcept` | Half width and height of the near plane, which is what ray generation needs. |

## Operations

| Method | Notes |
| --- | --- |
| `Vec3 xform(Vec3 view_point) const noexcept` | Projects a view-space point, with the perspective divide. |
| `Projection inverse() const noexcept` | |
| `Projection operator*(const Projection&, const Projection&)` | Matrix product. |

## Example

```cpp
const voxel::Projection projection = voxel::Projection::perspective(
    60.0F, 16.0F / 9.0F, voxel::ClipRange{0.05F, 100.0F});

const voxel::Vec2 half = projection.viewport_half_extents();
const voxel::Vec3 ndc = projection.xform(voxel::Vec3{0.0F, 0.0F, -1.0F});
```

See also: [Math](math.md), [Camera](../scene/camera.md),
[Rendering](../../rendering.md).
