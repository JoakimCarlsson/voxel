# Ray cast

```cpp
#include <voxel/ray_cast.hpp>
```

`RayCastQuery` describes a finite line segment through the physics world.
`origin + translation` is its end point, so the translation need not be a
unit vector. `PhysicsWorld::ray_cast` returns the closest box shape intersected
by that segment.

```cpp
const voxel::Vec2 pointer = voxel::Input::get().mouse_position_ndc();
const voxel::Vec3 direction = camera.project_ray_normal(pointer, aspect);
const voxel::RayCastQuery query{
    camera.project_ray_origin(pointer, aspect), direction * 100.0F};

if (const auto hit = scene.physics().ray_cast(query);
    hit && hit->rigid_body.valid()) {
    scene.rigid_body(hit->rigid_body)
        .apply_impulse(direction * 600.0F, hit->position);
}
```

## Query

| Field | Meaning |
| --- | --- |
| `Vec3 origin` | World-space start of the segment. |
| `Vec3 translation` | World-space displacement from start to end. |

A zero, infinite or NaN translation produces no hit. An infinite or NaN
origin also produces no hit. A shape containing the origin is ignored because
there is no unique entry surface normal. Merely touching a shape at the origin
does not count.

## Result

| Field | Meaning |
| --- | --- |
| `RigidBodyHandle rigid_body` | Valid when a rigid body was hit. |
| `StaticBodyHandle static_body` | Valid when a static body was hit. |
| `ShapeIndex shape` | Index of the box on the body. |
| `Vec3 position` | World-space surface point. |
| `Vec3 normal` | Unit world-space outward surface normal. |
| `float fraction` | Position along the input translation, in `(0, 1]`. |

Exactly one body handle is valid. `is_static()` tests which one, and
`distance(query)` returns `length(query.translation) * fraction`.

The query synchronizes changed body shapes and transforms with the broadphase.
It neither advances the simulation nor wakes a body. Equal-distance hits are
resolved in stable body and shape handle order.

Ray casting tests physics box shapes, including the merged box colliders built
for voxel bodies. It does not identify an individual voxel cell.

See also: [Physics world](physics-world.md),
[Rigid body](rigid-body.md), [Static body](static-body.md).
