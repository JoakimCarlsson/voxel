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
| `Vec2` | `float x, y` | Normalized device coordinates, half-extents and interface geometry. Comparable with `==`. |
| `Vec3` | `float x, y, z` | Positions and directions. Comparable with `==`. |
| `Color` | `float r, g, b` | Linear RGB, defaults to white. Equality is defaulted. |

## Vector operations

All are `constexpr` unless noted.

| Function | Notes |
| --- | --- |
| `operator+`, `operator-` | Component-wise, plus unary negation. |
| `operator*(Vec3, float)`, `operator*(float, Vec3)`, `operator/(Vec3, float)` | Scaling. |
| `Vec2 min(Vec2, Vec2)`, `Vec2 max(Vec2, Vec2)` | Component-wise. `Vec2` has the same arithmetic operators as `Vec3`. |
| `float dot(Vec3, Vec3)` | |
| `Vec3 cross(Vec3, Vec3)` | Right-handed. |
| `float length(Vec3)` | Not `constexpr`. |
| `Vec3 normalize(Vec3)` | Not `constexpr`. Undefined for a zero vector. |
| `Vec3 lerp(Vec3 a, Vec3 b, float t)` | Component-wise linear blend. Not clamped. |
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

`Basis` is also the engine's general 3x3 matrix, which is how physics stores
an inertia tensor.

| Function | Notes |
| --- | --- |
| `Vec3 operator*(const Basis&, Vec3)` | Rotates a vector into the basis. |
| `Basis transposed(const Basis&)` | The inverse rotation for an orthonormal basis. |
| `Basis operator*(const Basis&, const Basis&)` | Matrix product; `a * b` applies `b` first. `constexpr`. |
| `Basis operator+`, `operator-`, `operator*(const Basis&, float)` | Component-wise. `constexpr`. |
| `Basis scaled_identity(float)` | `constexpr`. |
| `Basis outer(Vec3 a, Vec3 b)` | Outer product `a bᵀ`. `constexpr`. |
| `float determinant(const Basis&)` | `constexpr`. |
| `Basis inverse(const Basis&)` | General inverse. Returns the identity for a singular matrix. |

## `Quat`

A unit quaternion `x, y, z, w`, defaulting to the identity. It is the
rotation representation physics integrates; `Basis` is derived from it.

| Function | Notes |
| --- | --- |
| `Quat operator*(Quat a, Quat b)` | Composition; `a * b` applies `b` first. `constexpr`. |
| `Quat conjugate(Quat)` | The inverse for a unit quaternion. `constexpr`. |
| `float dot(Quat, Quat)` | `constexpr`. |
| `Quat normalize(Quat)` | Returns the identity for a zero quaternion. |
| `Vec3 rotate(Quat, Vec3)` | |
| `Quat quat_from_axis_angle(Vec3 axis, float radians)` | Normalizes the axis. |
| `Quat quat_from_basis(const Basis&)`, `Basis basis_from_quat(Quat)` | Round trip up to sign. |
| `Vec3 basis_scale(const Basis&)` | Column lengths, with `x` negated when the basis is mirrored. |
| `Quat basis_rotation(const Basis&)` | The rotation left once the scale is divided out. |
| `Basis basis_from_rotation_scale(Quat, Vec3)` | Rotation with each column scaled; the inverse of the two above. |
| `Quat integrate_rotation(Quat q, Vec3 angular_delta)` | `normalize(q + ½ (ω q))`, the first-order step a physics substep takes with `angular_delta = ω h`. |
| `Quat slerp(Quat a, Quat b, float t)` | Shortest-arc spherical blend. Negates `b` when the pair is more than a quarter turn apart so the result never takes the long way round, and falls back to a normalized linear blend once the two are within `0.9995` of each other. Always returns a unit quaternion. |

## `Transform`

A `Basis basis` and a `Vec3 origin`. A rigid transform; there is no scale.

| Function | Notes |
| --- | --- |
| `Transform looking_at(Vec3 eye, Vec3 target, Vec3 up = world_up)` | Builds a transform at `eye` whose `-basis.z` points at `target`. |
| `Transform inverse_orthonormal(const Transform&)` | Cheap inverse that assumes an orthonormal basis. |
| `Transform operator*(const Transform&, const Transform&)` | Composition; `a * b` applies `b` first. `constexpr`. |
| `Mat4 to_mat4(const Transform&)` | |
| `Vec3 transform_point(const Transform&, Vec3)` | `constexpr`. Rotates then translates. |

## `Pose`

A `Vec3 position` and a `Quat rotation`: the rigid placement of a body in the
form physics keeps it, without the derived `Basis`. It exists so a pose can be
stored and blended without converting a basis back into a quaternion, which is
what render-time interpolation of physics results needs. Comparable with `==`.

| Function | Notes |
| --- | --- |
| `Pose interpolate(const Pose& a, const Pose& b, float t)` | `lerp` on the position and `slerp` on the rotation. Not clamped; the caller clamps `t`. |
| `Transform to_transform(const Pose&)` | Expands the rotation into a `Basis`. |

[Entity](../scene/entity.md) describes where the two poses come from and which
consumers the blended one reaches.

## `Aabb`

`Vec3 min, max`, an axis-aligned box in world space. All functions are
`constexpr`.

| Function | Notes |
| --- | --- |
| `bool overlaps(const Aabb&, const Aabb&)` | Touching counts as overlapping. |
| `bool contains(const Aabb& outer, const Aabb& inner)` | |
| `Aabb merge(const Aabb&, const Aabb&)` | Union bounds. |
| `Aabb grow(const Aabb&, float margin)` | Inflates every side. |
| `float surface_area(const Aabb&)` | |
| `Vec3 center(const Aabb&)` | |
| `Vec3 min(Vec3, Vec3)`, `Vec3 max(Vec3, Vec3)`, `Vec3 abs(Vec3)` | Component-wise helpers. |

## `Rect2`

`Vec2 position, size`, an axis-aligned rectangle with its origin at the
upper-left, used by the [user interface](../ui/ui-control.md). All members are
`constexpr` and equality is defaulted.

| Function | Notes |
| --- | --- |
| `float left()`, `top()`, `right()`, `bottom()` | Edge coordinates. |
| `Vec2 end()` | `position + size`. |
| `Vec2 center()` | |
| `bool contains(Vec2)` | Half-open: the lower and right edges are outside. |
| `Rect2 intersection(const Rect2&, const Rect2&)` | Empty when they do not overlap. |
| `Rect2 grow(const Rect2&, float amount)` | Inflates every side; a negative amount shrinks. |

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
