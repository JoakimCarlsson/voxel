# Ray cast

```rust
use voxel_engine::physics::collision::ray_cast::{Hit, Query};
```

`Query` describes a finite line segment through the physics world.
`origin + translation` is its end point, so the translation need not be a
unit vector. `World::ray_cast` returns the closest box shape intersected by
that segment. `Scene::ray_cast` runs the same query and wraps the hit in a
`SceneRayCastHit` with the entity that owns the body.

```rust
let origin = Vec3::new(0.0, 2.0, 0.0);
let direction = Vec3::new(0.0, -1.0, 0.0);
let query = Query {
    origin,
    translation: direction * 100.0,
};

if let Some(hit) = scene.ray_cast(&query) {
    if let Some(body) = scene.find_rigid_body(hit.entity) {
        if let Some(body) = scene.rigid_body_mut(body) {
            body.apply_impulse(direction * 600.0, hit.physics.position);
        }
    }
}
```

## Query

| Field | Meaning |
| --- | --- |
| `origin: Vec3` | World-space start of the segment. |
| `translation: Vec3` | World-space displacement from start to end. |

A zero, infinite or NaN translation produces no hit. An infinite or NaN
origin also produces no hit. A shape containing the origin is ignored because
there is no unique entry surface normal. Merely touching a shape at the origin
does not count.

## Result

| Field | Meaning |
| --- | --- |
| `rigid_body: RigidHandle` | Valid when a rigid body was hit. |
| `static_body: StaticHandle` | Valid when a static body was hit. |
| `shape: shape::Index` | Index of the box on the body. |
| `position: Vec3` | World-space surface point. |
| `normal: Vec3` | Unit world-space outward surface normal. |
| `fraction: f32` | Position along the input translation, in `(0, 1]`. |

Exactly one body handle is valid. `is_static()` tests which one, and
`distance(&query)` returns `translation.length() * fraction`.

`SceneRayCastHit` has `entity`, the owning entity or an invalid handle, and
`physics`, the `Hit` above.

The query synchronizes changed body shapes and transforms with the broadphase.
It neither advances the simulation nor wakes a body. Equal-distance hits are
resolved in stable body and shape handle order.

Ray casting tests physics box shapes and walks the solid cells of voxel shapes,
so a hollow voxel body is hit from inside and outside. It does not identify an
individual voxel cell.

See also: [Physics world](physics-world.md),
[Rigid body](rigid-body.md), [Static body](static-body.md).
