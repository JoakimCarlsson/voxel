# Box shape

```rust
use voxel_engine::physics::shape::{Cuboid, Index, MIN_HALF_EXTENT};
```

The one collider type. An oriented box in body space with a material. It is
named `Cuboid` because `Box` would shadow the standard type.

| Field | Default | Meaning |
| --- | --- | --- |
| `half_extents: Vec3` | `(0.5, 0.5, 0.5)` | Half the box size on each local axis, metres. |
| `transform: Transform` | identity | The box pose in body space. `origin` is the box centre. |
| `material: Material` | see [Physics material](physics-material.md) | Density, friction and restitution of this box. |

`shape::Index` is `u32`, the position of a shape in its body's list.

`MIN_HALF_EXTENT` is `0.001`. `add_box` on either body type clamps each half
extent to at least that, so a degenerate box still has volume and a usable
inertia tensor.

A shape of either body kind is named by `shape::Ref`: a `rigid` handle or a
`fixed` handle, whichever is valid, plus the shape index. `is_static()` tells
which.

Boxes are the collider for voxel bodies too: a voxel grid decomposes into
axis-aligned boxes in its own space, which is why there is no sphere or
capsule here.

## Collision detail

Two boxes collide through a 15-axis separating-axis test, then the incident
face is clipped against the reference face to give up to four contact points,
or a single point when two edges cross. Contact points sit halfway between the
two surfaces, and points within the speculative distance
(`4 * Settings::linear_slop`) count as touching before the surfaces meet, which
is what stops fast boxes tunnelling.

See also: [Rigid body](rigid-body.md), [Static body](static-body.md),
[Physics](../../physics.md).
