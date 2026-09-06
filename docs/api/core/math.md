# Math

```cpp
#include <voxel/math.hpp>
```

Small hand-rolled vector and matrix types. They exist rather than a third-party
library so the public API carries no external types and the engine's
conventions live in one place.

Everything is right-handed with +Y up and measured in metres. See
[Conventions](../../conventions.md).

## Vector and colour types

| Type | Fields | Notes |
| --- | --- | --- |
| `Vec2` | `float x, y` | Used for normalized device coordinates and half-extents. |
| `Vec3` | `float x, y, z` | Positions and directions. Comparable with `==`. |
| `Color` | `float r, g, b` | Linear RGB, defaults to white. |

## Vector operations

All are `constexpr` unless noted.

| Function | Notes |
| --- | --- |
| `operator+`, `operator-` | Component-wise, plus unary negation. |
| `operator*(Vec3, float)`, `operator*(float, Vec3)`, `operator/(Vec3, float)` | Scaling. |
| `float dot(Vec3, Vec3)` | |
| `Vec3 cross(Vec3, Vec3)` | Right-handed. |
| `float length(Vec3)` | Not `constexpr`. |
| `Vec3 normalize(Vec3)` | Not `constexpr`. Undefined for a zero vector. |
| `float radians(float degrees)`, `float degrees(float radians)` | |

| Constant | Value |
| --- | --- |
| `world_up` | `{0, 1, 0}` |

## `Mat4`

A column-major 4x4 matrix, `std::array<float, 16> m`, where element
(row, column) is `m[column * 4 + row]`. Matrices multiply column vectors, so
`a * b` applies `b` first.

| Function | Notes |
| --- | --- |
| `Mat4 identity()` | `constexpr`. |
| `Mat4 operator*(const Mat4&, const Mat4&)` | |
| `Mat4 inverse(const Mat4&)` | Returns the identity for a singular matrix rather than throwing. |
| `Vec3 transform_point(const Mat4&, Vec3)` | Transforms as a position with w = 1 and divides by the resulting w. |

## `Basis`

Three column vectors `x`, `y`, `z`, defaulting to the identity. For a camera or
light these are right, up and back, so forward is `-z`.

| Function | Notes |
| --- | --- |
| `Vec3 operator*(const Basis&, Vec3)` | Rotates a vector into the basis. |
| `Basis transposed(const Basis&)` | The inverse rotation for an orthonormal basis. |

## `Transform`

A `Basis basis` and a `Vec3 origin`. A rigid transform; there is no scale.

| Function | Notes |
| --- | --- |
| `Transform looking_at(Vec3 eye, Vec3 target, Vec3 up = world_up)` | Builds a transform at `eye` whose `-basis.z` points at `target`. |
| `Transform inverse_orthonormal(const Transform&)` | Cheap inverse that assumes an orthonormal basis. |
| `Mat4 to_mat4(const Transform&)` | |
| `Vec3 transform_point(const Transform&, Vec3)` | `constexpr`. Rotates then translates. |

## `ClipRange`

| Field | Default | Meaning |
| --- | --- | --- |
| `z_near` | `0.05` | Near plane distance in metres. |
| `z_far` | `4000` | Far plane distance in metres. |

It exists as an aggregate so near and far cannot be swapped at a call site, and
because clang-tidy rejects adjacent same-typed parameters.

## Example

```cpp
const voxel::Vec3 eye{3.4F, 2.2F, 3.6F};
const voxel::Vec3 target{0.8F, 0.3F, 0.8F};
const voxel::Transform transform = voxel::looking_at(eye, target);
const voxel::Vec3 forward = -transform.basis.z;
const voxel::Vec3 view_space =
    voxel::transform_point(voxel::inverse_orthonormal(transform), target);
```

See also: [Projection](projection.md), [Camera](../scene/camera.md),
[Conventions](../../conventions.md).
