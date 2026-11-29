# Voxel body blueprint

```rust
use voxel_engine::grid::{Dims, Material};
use voxel_engine::prelude::{BodyKind, VoxelBodyBlueprint, VoxelBodyConfig};
```

A `VoxelBodyBlueprint` is the palette and voxels of a
[voxel body](voxel-body.md) together with everything the engine derives from
them, built before the body exists. It belongs to no scene and is `Send` and
`Sync`, so a game builds it on a worker thread of its own and hands it to the
thread that owns the `Scene`. Creating the body from it moves its buffers in
and reads no voxel.

It is for bodies that appear while the game runs, such as terrain streamed in
around a player. Creating a body with `create_voxel_body_at` and filling it
with `set_palette` and `set_cells` costs, on the thread that owns the scene, a
copy of the voxels, then a pass over them in the next `step_physics` to build
the collider, then another in the renderer to build the occupancy bits it
traces rays through. For a 64 x 160 x 64 body that is about two milliseconds;
from a blueprint it is a few microseconds plus the upload of the voxels to the
GPU.

## Building

```rust
pub fn build(dims: Dims, palette: &[Material], cells: Vec<u8>) -> Result<VoxelBodyBlueprint, StageError>
pub fn with_mass(self) -> VoxelBodyBlueprint
pub const fn dims(&self) -> Dims
pub fn cells(&self) -> &[u8]
pub fn palette(&self) -> &[Material]
```

`build` takes the extent, a palette of `PALETTE_SIZE` materials and one
palette id per voxel, x fastest, then y, then z, as
[`Grid::set_cells`](voxel-grid.md) does. The voxels are taken, not copied. It
fails when an extent is 0 or above `MAX_DIM`, the palette is not 256 entries or
the count of voxels differs from `dims.volume()`. This call is where every
voxel is read: it builds the collision shape the physics step would build
(the solid and open-face bits of every cell and the row bounds of the surface)
and the renderer's occupancy words. It touches no scene, no device and no
global state.

`with_mass` also sums the mass, centre of mass and inertia of the voxels. A
dynamic body needs them in its first physics step and a static or kinematic
body never does, so call it on the building thread only for a blueprint meant
for a `BodyKind::Dynamic` body. Without it the first step sums them, to the
same values.

`Clone` copies the voxels and shares the collision data.

## Creating the body

```rust
// Scene
pub fn create_voxel_body_from_blueprint_at(&mut self, config: VoxelBodyConfig, blueprint: VoxelBodyBlueprint, transform: Transform) -> Result<Handle, StageError>
pub fn create_voxel_body_from_blueprint(&mut self, entity: Handle, config: VoxelBodyConfig, blueprint: VoxelBodyBlueprint) -> Result<Handle, StageError>
```

These are `create_voxel_body_at` and `create_voxel_body` for a body that
already holds the blueprint's palette, voxels and collision shape. The
[`VoxelBodyConfig`](voxel-body.md) gives the kind and the anchors;
`config.dims` must be the blueprint's extent, and a different one is an error
that creates nothing, the entity of the `_at` form included. The other errors
are those of `create_voxel_body`.

```rust
// On a worker thread of the game:
let blueprint = VoxelBodyBlueprint::build(dims, &palette, cells)?;

// On the thread that owns the scene:
let body = scene.create_voxel_body_from_blueprint_at(
    VoxelBodyConfig { dims, kind: BodyKind::Static, anchor_below: 0, anchor_sides: true },
    blueprint,
    pose,
)?;
```

## What is the same and what differs

A body made from a blueprint is the body the existing calls make. Its grid has
the same voxels and palette, its physics body has the same shape, and it
simulates bit for bit as a body filled through `set_cells`: what a blueprint
holds is a function of the extent, the palette and the voxels alone, built by
the code the physics step and the renderer run, so the result depends neither
on the thread that built it nor on when. Editing the grid afterwards works as
for any grid: the write advances `version()`, the next step rebuilds the
collider from the voxels and the renderer uploads them again and rebuilds its
occupancy.

Two things a game can observe differ:

- The physics body has its shape as soon as the body is created, where a body
  filled through its grid gets it in the next `step_physics`.
- `Grid::version()` starts at 1, where a grid created empty and then given a
  palette and voxels is at 3. Versions are compared for inequality, never
  counted.

## What stays on the scene's thread

Per body: the entity, the grid and physics body records, and the change log
entries, a few microseconds together. The renderer still copies the voxels
into its GPU buffer the first time it draws the grid, one byte per voxel, and
the world volume gathers the cells the grid covers on the GPU. Destroying the
body frees its buffers.

See also: [Voxel body](voxel-body.md), [Voxel grid](voxel-grid.md),
[Scene](../scene/scene.md).
