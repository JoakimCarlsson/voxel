# Shape cast

```rust
use voxel_engine::physics::collision::shape_cast::{
    Hit, OverlapContact, OverlapQuery, Query,
};
```

Box sweeps and box overlaps against the physics world. `Query` describes an
oriented box moved along a straight translation, and `World::shape_cast`
returns the first box shape it touches. `OverlapQuery` describes a box held
still, and `World::shape_overlap` fills a caller-owned slice with the contacts
where it penetrates other shapes. Both test the solid cells of voxel shapes
and the physics box shapes, like [ray casting](ray-cast.md).

`Scene::shape_cast` and `Scene::shape_overlap` run the same queries and attach
the owning entity to each result as `SceneShapeCastHit` and
`SceneOverlapContact`, each with `entity` and `physics` fields.
`Scene::shape_overlap(&query, limit)` returns a `Vec` of at most `limit`
contacts.

## Cast query

| Field | Default | Meaning |
| --- | --- | --- |
| `half_extents: Vec3` | `(0.5, 0.5, 0.5)` | Half size of the swept box on each local axis. |
| `from: Transform` | identity | World pose of the box at the start. |
| `translation: Vec3` | zero | World-space displacement from start to end. The box keeps its orientation. |
| `max_fraction: f32` | `1` | Hits beyond this fraction of the translation are ignored. Values above 1 are clamped to 1. |
| `exclude_rigid_body: RigidHandle` | invalid | A rigid body whose shapes are skipped, such as the mover's own. |
| `exclude_static_body: StaticHandle` | invalid | A static body whose shapes are skipped. |

A zero, infinite or NaN translation, a non-positive or NaN `max_fraction`, a
non-finite pose, or half extents that are non-finite or below the minimum box
half extent produce no hit.

## Cast result

| Field | Meaning |
| --- | --- |
| `rigid_body: RigidHandle` | Valid when a rigid body was hit. |
| `static_body: StaticHandle` | Valid when a static body was hit. |
| `shape: shape::Index` | Index of the box on the body. |
| `position: Vec3` | World-space contact point. |
| `normal: Vec3` | Unit world-space normal, pointing against the motion. |
| `fraction: f32` | Position along the input translation at the time of impact. |
| `initial_overlap: bool` | The box already overlapped the shape at the start. |

Exactly one body handle is valid. `is_static()` tests which one, and
`distance(&query)` returns `translation.length() * fraction`. Equal fractions
are resolved in stable shape order.

## Overlap query

| Field | Default | Meaning |
| --- | --- | --- |
| `half_extents: Vec3` | `(0.5, 0.5, 0.5)` | Half size of the box on each local axis. |
| `at: Transform` | identity | World pose of the box. |
| `exclude_rigid_body: RigidHandle` | invalid | A rigid body whose shapes are skipped. |
| `exclude_static_body: StaticHandle` | invalid | A static body whose shapes are skipped. |

## Overlap contact

| Field | Meaning |
| --- | --- |
| `rigid_body`, `static_body` | As in the cast result. `is_static()` tests which is valid. |
| `shape: shape::Index` | Index of the box on the body. |
| `position: Vec3` | World-space contact point. |
| `normal: Vec3` | World-space contact normal. |
| `depth: f32` | Penetration depth in metres. |

`shape_overlap` returns the number of contacts written, which is at most
`out.len()`. It considers the 64 candidate shapes with the lowest ordering
keys and writes up to one contact per manifold point of each, so a crowded
query is truncated in a stable order. An empty slice or an invalid query
returns 0.

Both queries synchronize changed body shapes and transforms with the
broadphase, and neither advances the simulation nor wakes a body.

See also: [Physics world](physics-world.md), [Ray cast](ray-cast.md),
[Rigid body](rigid-body.md), [Static body](static-body.md),
[Physics](../../physics.md).
