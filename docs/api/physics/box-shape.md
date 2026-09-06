# Box shape

```cpp
#include <voxel/box_shape.hpp>
```

The one collider type. A box in body space with a material.

| Field | Default | Meaning |
| --- | --- | --- |
| `Vec3 half_extents` | `{0.5, 0.5, 0.5}` | Half the box size on each local axis, metres. |
| `Transform transform` | identity | The box pose in body space. `origin` is the box centre. |
| `PhysicsMaterial material` | see [Physics material](physics-material.md) | Density, friction and restitution of this box. |

`ShapeIndex` is `std::uint32_t`, the position of a shape in its body's list.

`min_box_half_extent` is `0.001F`. `add_box` on either body type clamps each
half extent to at least that, so a degenerate box still has volume and a
usable inertia tensor.

Boxes are the collider for voxel bodies too: a voxel grid decomposes into
axis-aligned boxes in its own space, which is why there is no sphere or
capsule here.

## Collision detail

Two boxes collide through a 15-axis separating-axis test, then the incident
face is clipped against the reference face to give up to four contact points,
or a single point when two edges cross. Contact points sit halfway between the
two surfaces, and points within the speculative distance
(`4 * PhysicsSettings::linear_slop`) count as touching before the surfaces
meet, which is what stops fast boxes tunnelling.

See also: [Rigid body](rigid-body.md), [Static body](static-body.md),
[Physics](../../physics.md).
