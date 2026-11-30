# Math

```rust
use voxel_engine::math::{Aabb, Basis, Mat4, Quat, Transform, Vec3};
```

Small hand-rolled vector and matrix types in the `voxel_math` crate, which
`voxel_engine` re-exports as `math`. They exist rather than a third-party
library so the public API carries no external types and the engine's
conventions live in one place.

Everything is right-handed with +Y up and measured in metres. All types are
`f32`, `Copy` and comparable with `==`, and operations are evaluated in a fixed
order so results are reproducible bit for bit.

## `Vec3`

Fields `x`, `y`, `z`. Positions and directions.

| Member | Notes |
| --- | --- |
| `Vec3::ZERO`, `Vec3::new(x, y, z)` | `const`. |
| `from_array([f32; 3])`, `to_array()` | `const`. |
| `+`, `-`, unary `-`, `+=`, `-=` | Component-wise. |
| `Vec3 * f32`, `f32 * Vec3`, `Vec3 / f32`, `*=` | Scaling. |
| `dot(self, other)` | |
| `cross(self, other)` | Right-handed. |
| `length(self)` | |
| `normalize(self)` | A zero vector is not guarded and yields NaN components. |
| `lerp(self, other, t)` | Component-wise linear blend. Not clamped. |
| `min(self, other)`, `max(self, other)`, `abs(self)` | Component-wise. On ties and NaN the component of `other` wins. |

Scalar `min`, `max` and `clamp` are free functions in `voxel_math`. They take
the first argument when the comparison is false and never panic, even for NaN
or `low > high`, which `f32::min` and `f32::clamp` do not promise.
`floor_to_i32` and `ceil_to_i32` give `value.floor() as i32` and
`value.ceil() as i32` without a call into a mathematics library; out of range
they give the nearest `i32`, and zero for NaN.

## `Mat4`

A column-major 4x4 matrix, `m: [f32; 16]`, where element (row, column) is
`m[column * 4 + row]`. Matrices multiply column vectors, so `a.mul(&b)` applies
`b` first.

| Member | Notes |
| --- | --- |
| `Mat4::IDENTITY`, `Mat4::ZERO` | |
| `Mat4::from_transform(&Transform)` | |
| `mul(&self, &Mat4)` | Matrix product. |
| `inverse(&self)` | Returns the identity for a singular matrix. |
| `transform_point(&self, Vec3)` | Transforms as a position with w = 1 and divides by the resulting w. |

Projection matrices are built by [`voxel_math::projection`](projection.md).

## `Basis`

Three column vectors `x`, `y`, `z`, defaulting to the identity. For a camera or
light these are right, up and back, so forward is `-z`.

`Basis` is also the engine's general 3x3 matrix, which is how physics stores
an inertia tensor.

| Member | Notes |
| --- | --- |
| `Basis::IDENTITY`, `Basis::new(x, y, z)` | `const`. |
| `Basis * Vec3`, `apply(&self, Vec3)` | Rotates a vector into the basis. |
| `Basis * Basis`, `compose(&self, &Basis)` | Matrix product; `a * b` applies `b` first. |
| `Basis + Basis`, `Basis - Basis`, `Basis * f32` | Component-wise. |
| `transposed()` | The inverse rotation for an orthonormal basis. |
| `scaled_identity(f32)` | |
| `outer(a, b)` | Outer product `a bᵀ`. |
| `determinant()` | |
| `inverse()` | General inverse. Returns the identity when the determinant is exactly zero. |

## `Quat`

A quaternion `x, y, z, w`, defaulting to the identity. It is the rotation
representation physics integrates; `Basis` is derived from it.

| Member | Notes |
| --- | --- |
| `Quat::IDENTITY`, `Quat::new(x, y, z, w)` | `const`. |
| `from_array([f32; 4])`, `to_array()` | `const`. |
| `Quat * Quat` | Composition; `a * b` applies `b` first. |
| `conjugate()` | The inverse for a unit quaternion. |
| `negated()`, `dot(other)` | |
| `normalized()`, `normalize()` | Return the identity for a zero quaternion. |
| `rotate(Vec3)` | |
| `from_axis_angle(axis, radians)` | Normalizes the axis. |
| `from_basis(Basis)`, `to_basis()` | Round trip up to sign. |
| `integrate(angular_delta: Vec3)` | `normalize(q + ½ (ω q))`, the first-order step a physics substep takes with `angular_delta = ω h`. |
| `slerp(self, other, t)` | Shortest-arc spherical blend. Negates `other` when the pair is more than a quarter turn apart so the result never takes the long way round, and falls back to a normalized linear blend once the two are within `0.9995` of each other. Always returns a unit quaternion. |

## `Transform`

A `basis: Basis` and an `origin: Vec3`. A rigid transform; there is no scale
unless the basis carries one.

| Member | Notes |
| --- | --- |
| `Transform::IDENTITY`, `Transform::new(basis, origin)` | `const`. |
| `Transform * Transform`, `compose(&self, &Transform)` | Composition; `a * b` applies `b` first. |
| `transform_point(&self, Vec3)` | Rotates then translates. |
| `inverse_orthonormal(&self)` | Cheap inverse that assumes an orthonormal basis. |

`voxel_scene::looking_at(eye, target, up) -> Transform` builds a transform at
`eye` whose `-basis.z` points at `target`, keeping `up` upward.

## `Aabb`

`min: Vec3`, `max: Vec3`, an axis-aligned box in world space.

| Member | Notes |
| --- | --- |
| `Aabb::new(min, max)` | `const`. |
| `overlaps(&self, &Aabb)` | Touching counts as overlapping. |
| `contains(&self, inner: &Aabb)` | |
| `merge(&self, &Aabb)` | Union bounds. |
| `grow(&self, margin)` | Inflates every side. |
| `surface_area()`, `center()` | |

Two-dimensional interface geometry, `Vec2`, `Rect` and `Color`, is defined by
the [user interface](../ui/ui-types.md) rather than here.

## Example

```rust
let eye = Vec3::new(3.4, 2.2, 3.6);
let target = Vec3::new(0.8, 0.3, 0.8);
let transform = voxel_scene::looking_at(eye, target, Vec3::new(0.0, 1.0, 0.0));
let forward = -transform.basis.z;
let view_space = transform.inverse_orthonormal().transform_point(target);
```

See also: [Projection](projection.md), [Camera](../scene/camera.md).
