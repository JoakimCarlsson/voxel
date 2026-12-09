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
| `voxels: Option<Arc<VoxelCollision>>` | `None` | The voxel grid the box bounds. When set, the solid cells collide in place of the box and take their materials from the grid. |

`Cuboid::from_voxels(voxels, transform)` builds the shape of a grid: its box is
the extent of the grid, placed in body space by `transform`, whose `origin` is
the middle of the grid. `VoxelCollision::new(dims, size, ids, physical,
materials)` builds the collision data from palette ids, a table of which ids are
solid and a material per id. It marks the faces of each solid cell that touch an
empty cell, and sums mass, centre of mass and inertia over the solid cells.
`VoxelCollision::patch(&mut self, ids, physical, materials, changed)` brings
the data up to date in place with ids that differ from the ones it was built
from only inside the boxes of `changed`, each a lowest and a highest cell: it
redoes the rows the boxes touch and nothing else, which is what the scene does
after an impact chips a large body. `same_cells(&self, other)` tells whether
two hold the same cells, whatever their material tables keep beyond the ids
in use. `solid_box_material(&self)` returns the material of the grid when
every cell is solid and has the same palette id, and `None` otherwise: such a
grid is exactly its box and collides as one. Patching a cell empty or to another
id clears it. `clear(&mut self, runs)` empties stretches of cells, each the
linear index of its first cell and the number of cells that follow along x,
and leaves what `patch` leaves with those cells empty, without comparing a
row to find them. `copy_with(&self, each)` is a clone whose cells are copied
in parts as jobs of `each`, which runs the job it is handed for every index
below the count it is handed, on whatever threads it has: the data of a
building is tens of megabytes.

`shape::Index` is `u32`, the position of a shape in its body's list.

`MIN_HALF_EXTENT` is `0.001`. `add_box` on either body type clamps each half
extent to at least that, so a degenerate box still has volume and a usable
inertia tensor.

A shape of either body kind is named by `shape::Ref`: a `rigid` handle or a
`fixed` handle, whichever is valid, plus the shape index. `is_static()` tells
which.

A voxel body is one shape holding a `VoxelCollision` in its `voxels` field. Only
cells with an open face collide, and a contact whose normal points through a
face that touches another solid cell is discarded, so bodies do not catch on
the seams of a flat surface. A pair of shapes that involves a voxel shape can
make up to four contacts, one for each distinct normal.

## Collision detail

Two boxes collide through a 15-axis separating-axis test, then the incident
face is clipped against the reference face to give up to four contact points,
or a single point when two edges cross. Contact points sit halfway between the
two surfaces, and points within the speculative distance
(`4 * Settings::linear_slop`) count as touching before the surfaces meet, which
is what stops fast boxes tunnelling.

See also: [Rigid body](rigid-body.md), [Static body](static-body.md),
[Physics](../../physics.md).
