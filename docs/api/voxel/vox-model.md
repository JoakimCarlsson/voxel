# Vox model

```cpp
#include <voxel/vox_model.hpp>
```

A MagicaVoxel `.vox` file loaded into engine space: its named models, the scene
graph that places them, and one 256-entry palette. This is the engine's only
model importer, and MagicaVoxel is therefore the geometry editor.

`VoxModel` depends on nothing but the standard library, [math](../core/math.md),
[Material](material.md) and [Voxel grid](voxel-grid.md), so it can be built and
tested without a window or a graphics device. It holds no scene objects; turning
one into live geometry is the job of a
[`voxel.model` component](../authoring/component-type.md) and
[scene realisation](../scene/scene-realization.md).

## Layout

- Cells arrive in engine layout: x-fastest, `index = x + dims.x * (y + dims.y * z)`.
- A `VoxObject`'s local origin is its min corner, exactly like `VoxelGrid`.
- A `VoxPlacement` transform is **absolute**, already accumulated down the
  `.vox` scene graph. `parent` is structural information only; nothing needs
  composing. A shape placement's transform can be handed straight to
  `VoxelGrid::set_transform`.
- Palette index *i* becomes `MaterialId` *i*, so the band decides the material
  type. See [Material](material.md).

## Conversions applied on import

MagicaVoxel and the engine disagree about several things, and the reader
resolves each one. The details and their rationale are in
[Conventions](../../conventions.md).

| Difference | Resolution |
| --- | --- |
| MagicaVoxel is Z-up, the engine is Y-up | Rotated by `(x, y, z)` to `(x, z, -y)`, so dims become `(sx, sz, sy)` and cell `(x, y, z)` reads `.vox` cell `(x, sy - 1 - z, y)`. |
| A model's `nTRN` translation positions its centre | Converted to the min corner the grid transform expects. |
| A node may be mirrored, not just rotated | The mirror is baked into the cells so every basis stays a rotation. |
| Palette colours are sRGB | Converted to the linear RGB the API requires. |
| `MATL` is written for all 256 slots, almost always at defaults | Only a non-`_diffuse` `_type` is honoured, so band shading defaults survive. `_metal` sets metallic and roughness; `_glass` sets transmission and roughness, with `_trans` interpreted as opacity (`1 - _trans` becomes transmission). |
| `IMAP` looks like an index remap | Ignored. It is MagicaVoxel's palette editor ordering, not a remap of cell indices. |

## Types

| Type | Fields |
| --- | --- |
| `VoxObject` | `std::string name`, `GridDims dims`, `std::vector<MaterialId> cells` |
| `VoxPlacement` | `std::string name`, `Transform transform`, `std::int32_t parent`, `std::int32_t object` |

`VoxObject::name` and `VoxPlacement::name` come from the `_name` attribute of
the `nTRN` node above a shape, which is what MagicaVoxel shows as the object
name and what a voxel model component addresses. A placement with
`object == -1` is a group.

## Reading

| Method | Returns |
| --- | --- |
| `std::span<const VoxObject> objects() const noexcept` | Every distinct model, in scene-graph order. |
| `const VoxObject* find_object(std::string_view) const noexcept` | The named model, or `nullptr`. |
| `std::span<const VoxPlacement> placements() const noexcept` | The scene graph, pre-order. |
| `std::span<const Material> palette() const noexcept` | Always 256 entries. |

## Loading

```cpp
[[nodiscard]] VoxModel read_vox_model(std::span<const std::byte> bytes);
[[nodiscard]] VoxModel load_vox_model(const std::filesystem::path& path);
```

Versions 150 and 200 are both accepted. Both throw `std::runtime_error` for a
bad magic number, an unsupported version, a truncated chunk, a voxel outside its
model, or voxels stored in a compressed `TDCZ` chunk instead of `XYZI`;
and `std::invalid_argument` when a model exceeds `VoxelGrid::max_dim` on any
axis. `read_vox_model` takes bytes so it stays testable without data files.

A file with no scene graph still loads: each model becomes one object placed at
the origin.

## Example

```cpp
const voxel::VoxModel model = voxel::load_vox_model("assets/vox/cabin.vox");
const voxel::VoxObject* body = model.find_object("body");

const voxel::VoxelGridHandle handle = scene.create_voxel_grid(body->dims);
voxel::VoxelGrid& grid = scene.voxel_grid(handle);
grid.set_palette(model.palette());
grid.set_cells(body->cells);
grid.set_transform(model.placements()[1].transform);
```

That paints one named model into a grid at the pose the artist gave it in
MagicaVoxel. [Scene realisation](../scene/scene-realization.md) does this for a
whole document.

See also: [Entity document](../authoring/entity-document.md),
[Scene realisation](../scene/scene-realization.md),
[Asset library](../asset-library.md), [Voxel grid](voxel-grid.md),
[Material](material.md), [Conventions](../../conventions.md).
