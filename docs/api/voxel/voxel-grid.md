# Voxel grid

```rust
use voxel_engine::grid::{CellBox, Coord, Dims, Grid};
```

A dense block of voxels with one material per cell, its own 256-entry palette
and a rigid transform placing it in the world. This is the only geometry the
renderer draws.

`Grid` lives in the `voxel_grid` crate, re-exported as `voxel_engine::grid`.
It depends only on [math](../core/math.md), so it can be built and tested
without a window or a graphics device.

A scene creates grids with `Scene::create_voxel_grid_at(dims, origin)`, which
makes an empty grid of the default palette on a new entity, or
`create_voxel_grid(entity, grid)`, which attaches a grid you built to an
entity. `voxel_grid` and `voxel_grid_mut` look one up by handle and return
`Option`. Shadow and occlusion rays cross between grids. How much of a grid is
drawn is not part of the grid: the scene holds it, see
[Grid fade](../scene/grid-fade.md).

## Layout

- A voxel is `VOXEL_SIZE_METERS`, which is 0.1 m.
- Voxel `(x, y, z)` occupies the grid-space box from `v * 0.1` to
  `(v + 1) * 0.1`, mapped to the world by `transform()`. With the default
  identity basis that is `origin + v * 0.1` to `origin + (v + 1) * 0.1`.
- Cells are stored x-fastest: `index = x + dims.x * (y + dims.y * z)`.
- Material 0 is empty. Materials 1 to 255 index the palette, and the id
  also decides the material type through its band. See
  [Material](material.md).

## Constants

| Constant | Value | Meaning |
| --- | --- | --- |
| `VOXEL_SIZE_METERS` | `0.1` | Edge length of one voxel. |
| `MAX_DIM` | `512` | Largest allowed dimension on any axis. |
| `PALETTE_SIZE` | `256` | Palette entries per grid. |

## Types

| Type | Fields |
| --- | --- |
| `Material`, `Color` | Defined in [Material](material.md). |
| `Dims` | `x`, `y`, `z: u32`. `volume()` is the cell count. |
| `Coord` | `x`, `y`, `z: u32` |
| `CellBox` | `Coord min, max`, both inclusive. |
| `Error` | `DimensionOutOfRange`, `CoordinateOutsideGrid`, `BoxOutsideGrid`, `BoxInverted`, `CellCountMismatch`, `PaletteSizeMismatch`. |

## Construction

```rust
pub fn new(dims: Dims, origin: Vec3, palette: &[Material]) -> Result<Grid, Error>
```

Fails with `DimensionOutOfRange` when any dimension is 0 or above `MAX_DIM`,
and with `PaletteSizeMismatch` unless the palette has `PALETTE_SIZE` entries.
All cells start empty. Pass `voxel_stage::default_palette()` for the palette to
give every id `default_material(id)`, so a grid has sensible physics for
whichever band an author paints into before `set_material` is ever called. See
[Material](material.md).

```rust
pub fn from_cells(dims: Dims, origin: Vec3, palette: &[Material], cells: Vec<u8>) -> Result<Grid, Error>
```

Creates a grid that owns the given cells, x fastest, then y, then z, without
copying them; the palette is copied. Fails as `new` does, and with
`CellCountMismatch` unless there are `dims.volume()` cells. Its `version()` is
1.

```rust
pub fn with_palette_of(dims: Dims, origin: Vec3, source: &Grid) -> Result<Grid, Error>
```

Creates an empty grid that shares the palette of `source`, at its
`palette_version()`, without copying it. Fails with `DimensionOutOfRange` as
`new` does. A palette is 256 materials, far more than the voxels of a small
grid, so a game that makes many grids of one palette makes the first with
`new` and the rest with this. A palette stays shared until it is written:
`set_material` or `set_palette` on one grid copies the palette for that grid
alone and the others keep theirs. A clone of a grid and the pieces destruction
cuts from it share the palette of their source in the same way. A clone
shares the voxels of its source as well, until one of the two is written:
taking a picture of a grid of millions of voxels costs nothing, and the
first write to either copies them.

## Reading and writing

| Method | Notes |
| --- | --- |
| `dims(&self) -> Dims` | |
| `transform(&self) -> &Transform` / `set_transform(&mut self, &Transform)` | Rigid pose of the grid. A rigid body with `set_voxel_grid` writes this after every step. Setting an unchanged value is a no-op. |
| `contains(&self, Coord) -> bool` | |
| `get(&self, Coord) -> Result<u8, Error>` | `CoordinateOutsideGrid` outside the grid. |
| `set(&mut self, Coord, u8) -> Result<(), Error>` | `CoordinateOutsideGrid` outside the grid. |
| `fill(&mut self, CellBox, u8) -> Result<(), Error>` | Inclusive on both corners. `BoxOutsideGrid` when a corner is outside, `BoxInverted` when `max` is below `min` on any axis. |
| `set_cells(&mut self, &[u8]) -> Result<(), Error>` | Replaces every cell in one write. `CellCountMismatch` unless the count matches the dimensions. |
| `retain_cells(&mut self, keep: impl FnMut(usize) -> bool)` | Clears every cell, by linear index, the predicate rejects. |
| `set_material(&mut self, u8, Material)` | Palette entry. Index 0 is storable but never drawn. |
| `set_palette(&mut self, &[Material]) -> Result<(), Error>` | Replaces the whole palette in one write. `PaletteSizeMismatch` unless there are exactly `PALETTE_SIZE` entries. |
| `index_of(Coord) -> usize`, `coord_of(usize) -> Coord` | Linear index conversion. |

## Bulk access

| Method | Returns |
| --- | --- |
| `cells(&self) -> &[u8]` | All cells, x-fastest. |
| `palette(&self) -> &[Material]` | Always 256 entries. |
| `weakest_strength(&self) -> f32` | The least finite `strength` among the materials the cells may have; infinite when none breaks. A material whose cells were all cleared may still count. |
| `version(&self) -> u64` | Starts at 1, increases on every content mutation. |
| `palette_version(&self) -> u64` | Starts at 1, increases on `set_material` and `set_palette` only. |
| `shares_palette(&self, other: &Grid) -> bool` | Whether the two grids hold one palette between them. With equal `palette_version()` their materials are the same. |
| `cells_changed_since(&self, version: u64) -> Vec<CellBox>` | Boxes that between them hold every cell written since the grid had that `version()`. Empty when that is not known. |
| `transform_version(&self) -> u64` | Starts at 1, increases when the transform changes. |

`version()` is how the renderer knows a grid's cells or palette changed. It
advances on `set`, `fill`, `set_cells`, `retain_cells` (when a cell was
cleared), `set_material` and `set_palette`, and triggers a re-upload of the
voxel data. `transform_version()` advances on `set_transform`, and only
re-uploads the grid table, so a moving body is cheap. Compare either for
inequality rather than counting.

`cells_changed_since` is what keeps an edit of a large grid cheap. A grid
remembers the boxes of its latest 256 cell writes, uniting the oldest when
there are more, and the physics collider and the renderer's copy of the grid
are brought up to date inside those boxes instead of being rebuilt: a `set` or
a small `fill` in a 256-cubed grid costs the rows it touched, not sixteen
million cells. Cells cleared together, as by a hole or a piece that came
away, are told apart into up to 128 boxes, each within one tile of 16 rows by
16 layers, so the boxes lie close around what changed whatever its shape.
`fewer_boxes(boxes, most)` joins boxes into at most `most` that hold the same
cells, for what costs a box more than it costs a cell. The answer is empty,
and everything is rebuilt, when the
version asked for is older than what the grid remembers or a write since then
was not a box: `set_cells`, `set_material` and `set_palette`.

`set_cells` and `set_palette` each advance `version()` exactly once, which is
why loading a model uses them instead of a `set` per cell. A 64-cubed model is
262144 cells, and painting it one at a time would re-upload and rescan the
grid 262144 times. [Vox model](vox-model.md) writes through them.

## Example

```rust
use voxel_engine::grid::{CellBox, Color, Coord, Dims, MaterialType, default_material,
    material_band_first};
use voxel_engine::math::Vec3;

let handle = scene.create_voxel_grid_at(Dims { x: 16, y: 8, z: 16 }, Vec3::ZERO)?;
let grid = scene.voxel_grid_mut(handle).expect("grid exists");

let floor = material_band_first(MaterialType::Concrete);
let crate_id = material_band_first(MaterialType::Wood);

let mut painted = default_material(crate_id);
painted.color = Color { r: 0.95, g: 0.50, b: 0.10 };
grid.set_material(crate_id, painted);

grid.fill(CellBox { min: Coord { x: 0, y: 0, z: 0 }, max: Coord { x: 15, y: 0, z: 15 } }, floor)?;
grid.fill(CellBox { min: Coord { x: 6, y: 1, z: 6 }, max: Coord { x: 8, y: 3, z: 8 } }, crate_id)?;
```

That builds a 1.6 m concrete floor with a 0.3 m wooden cube on it. The floor
keeps the concrete band's density and strength without a `set_material` call.

See also: [Material](material.md), [Vox model](vox-model.md),
[Scene](../scene/scene.md),
[Math](../core/math.md),
[Voxel body](voxel-body.md).
