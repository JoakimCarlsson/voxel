# Shape cast

```cpp
#include <voxel/shape_cast.hpp>
```

Box sweeps and box overlaps against the physics world. `ShapeCastQuery`
describes an oriented box moved along a straight translation, and
`PhysicsWorld::shape_cast` returns the first box shape it touches.
`ShapeOverlapQuery` describes a box held still, and `PhysicsWorld::shape_overlap`
fills a caller-owned span with the contacts where it penetrates other shapes.
Both ignore voxel cells and test the physics box shapes, like
[ray casting](ray-cast.md).

## Cast query

| Field | Default | Meaning |
| --- | --- | --- |
| `Vec3 half_extents` | `{0.5, 0.5, 0.5}` | Half size of the swept box on each local axis. |
| `Transform from` | identity | World pose of the box at the start. |
| `Vec3 translation` | `{0, 0, 0}` | World-space displacement from start to end. The box keeps its orientation. |
| `float max_fraction` | `1` | Hits beyond this fraction of the translation are ignored. Values above 1 are clamped to 1. |
| `RigidBodyHandle exclude_rigid_body` | none | A rigid body whose shapes are skipped, such as the mover's own. |
| `StaticBodyHandle exclude_static_body` | none | A static body whose shapes are skipped. |

A zero, infinite or NaN translation, a non-positive or NaN `max_fraction`, a
non-finite pose, or half extents that are non-finite or below the minimum box
half extent produce no hit.

## Cast result

| Field | Meaning |
| --- | --- |
| `RigidBodyHandle rigid_body` | Valid when a rigid body was hit. |
| `StaticBodyHandle static_body` | Valid when a static body was hit. |
| `ShapeIndex shape` | Index of the box on the body. |
| `Vec3 position` | World-space contact point. |
| `Vec3 normal` | Unit world-space normal. |
| `float fraction` | Position along the input translation at the time of impact. |
| `bool initial_overlap` | The box already overlapped the shape at the start. |

Exactly one body handle is valid. `is_static()` tests which one, and
`distance(query)` returns `length(query.translation) * fraction`. Equal
fractions are resolved in stable shape order.

## Overlap query

| Field | Default | Meaning |
| --- | --- | --- |
| `Vec3 half_extents` | `{0.5, 0.5, 0.5}` | Half size of the box on each local axis. |
| `Transform at` | identity | World pose of the box. |
| `RigidBodyHandle exclude_rigid_body` | none | A rigid body whose shapes are skipped. |
| `StaticBodyHandle exclude_static_body` | none | A static body whose shapes are skipped. |

## Overlap contact

| Field | Meaning |
| --- | --- |
| `RigidBodyHandle rigid_body`, `StaticBodyHandle static_body` | As in the cast result. `is_static()` tests which is valid. |
| `ShapeIndex shape` | Index of the box on the body. |
| `Vec3 position` | World-space contact point. |
| `Vec3 normal` | World-space normal pointing from the other shape toward the query box. |
| `float depth` | Penetration depth in metres, always positive. |

`shape_overlap` returns the number of contacts written, which is at most
`out.size()`. It considers the 64 candidate shapes with the lowest ordering
keys and writes up to one contact per manifold point of each, so a crowded
query is truncated in a stable order. An empty span or an invalid query returns
0.

Both queries synchronize changed body shapes and transforms with the
broadphase, and neither advances the simulation nor wakes a body.

See also: [Physics world](physics-world.md), [Ray cast](ray-cast.md),
[Rigid body](rigid-body.md), [Static body](static-body.md),
[Physics](../../physics.md).
