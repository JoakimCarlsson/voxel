# Vox model

```rust
use voxel_assets::{VoxModel, VoxObject, VoxPlacement};
```

A MagicaVoxel `.vox` file loaded into engine space: its named models, the scene
graph that places them, and one 256-entry palette. This is the engine's only
model importer, and MagicaVoxel is therefore the geometry editor.

`VoxModel` lives in `voxel_assets` and is built on the parser in `voxel_vox`.
It depends only on [math](../core/math.md), [Material](material.md) and
[Voxel grid](voxel-grid.md), so it can be used and tested without a window or a
graphics device. It holds no scene objects; turning
one into live geometry is the job of a
[`voxel.model` component](../authoring/component-type.md) and
[scene realisation](../scene/scene-realization.md).

## Layout

- Cells arrive in engine layout: x-fastest, `index = x + dims.x * (y + dims.y * z)`.
- A `VoxObject`'s local origin is its min corner, exactly like `Grid`.
- A `VoxPlacement` transform is **absolute**, already accumulated down the
  `.vox` scene graph. `parent` is structural information only; nothing needs
  composing. A shape placement's transform can be handed straight to
  `Grid::set_transform`.
- Palette index *i* becomes material id *i*, so the band decides the material
  type. See [Material](material.md).

## Conversions applied on import

MagicaVoxel and the engine disagree about several things, and the reader
resolves each one.

| Difference | Resolution |
| --- | --- |
| MagicaVoxel is Z-up, the engine is Y-up | Rotated by `(x, y, z)` to `(x, z, -y)`, so dims become `(sx, sz, sy)` and cell `(x, y, z)` reads `.vox` cell `(x, sy - 1 - z, y)`. |
| A model's `nTRN` translation positions its centre | Converted to the min corner the grid transform expects. |
| A node may be mirrored, not just rotated | The mirror is baked into the cells so every basis stays a rotation. |
| Palette colours are sRGB | Converted to the linear RGB the API requires. |
| `MATL` is written for all 256 slots, almost always at defaults | Only a non-`_diffuse` `_type` is honoured, so band shading defaults survive. `_metal` sets metallic and roughness; `_glass` sets transmission and roughness, with `_trans` interpreted as opacity (`1 - _trans` becomes transmission); `_emit` sets emissive from `_flux`. |
| `IMAP` looks like an index remap | Ignored. It is MagicaVoxel's palette editor ordering, not a remap of cell indices. |

## Types

| Type | Fields |
| --- | --- |
| `VoxObject` | `name: String`, `dims: Dims`, `cells: Vec<u8>` |
| `VoxPlacement` | `name: String`, `transform: Transform`, `parent: i32`, `object: i32` |

`VoxObject::name` and `VoxPlacement::name` come from the `_name` attribute of
the `nTRN` node above a shape, which is what MagicaVoxel shows as the object
name and what a voxel model component addresses. A placement with
`object == -1` is a group.

## Reading

| Method | Returns |
| --- | --- |
| `objects(&self) -> &[VoxObject]` | Every distinct model, in scene-graph order. |
| `find_object(&self, name: &str) -> Option<&VoxObject>` | The first model with the name. |
| `placements(&self) -> &[VoxPlacement]` | The scene graph, pre-order. |
| `palette(&self) -> &[Material]` | Always 256 entries. |
| `set_material(&mut self, id: u8, Material)` | Replaces one palette entry. |
| `voxel_assets::local_bounds(&VoxObject) -> Aabb` | The box an object occupies in its own space. |

## Loading

```rust
pub fn read(bytes: &[u8]) -> Result<VoxModel, String>
pub fn load(path: &Path) -> Result<VoxModel, String>
```

Both are associated functions of `VoxModel`. Versions 150 and 200 are both
accepted. The error string describes a bad magic number, an unsupported
version, a truncated chunk, a voxel outside its model, a model beyond 256 cells
on any axis, or voxels stored in a compressed `TDCZ` chunk instead of `XYZI`.
`read` takes bytes so it stays testable without data files.

A file with no scene graph still loads: each model becomes one object placed at
the origin.

## Painting grids

| Method | Notes |
| --- | --- |
| `new_grid(&self, &VoxObject, origin: Vec3) -> Result<Grid, String>` | Creates a grid of the object's extent and paints it. |
| `paint(&self, &mut Grid, &VoxObject) -> Result<(), String>` | Copies the palette and the cells into an existing grid with one `set_palette` and one `set_cells`. |

## Example

```rust
let model = VoxModel::load(Path::new("assets/vox/cabin.vox"))?;
let body = model.find_object("body").expect("model has a body");

let grid = model.new_grid(body, Vec3::ZERO)?;
let entity = scene.create_entity(config)?;
let handle = scene.create_voxel_grid(entity, grid)?;
```

That paints one named model into a grid on an entity; the grid takes the
entity's transform. [Scene realisation](../scene/scene-realization.md) does this for a
whole document.

See also: [Entity document](../authoring/entity-document.md),
[Scene realisation](../scene/scene-realization.md),
[Asset library](../asset-library.md), [Voxel grid](voxel-grid.md),
[Material](material.md).
