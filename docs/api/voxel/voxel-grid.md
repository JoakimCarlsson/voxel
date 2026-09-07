# Voxel grid

```cpp
#include <voxel/voxel_grid.hpp>
```

A dense block of voxels with one material per cell, its own 256-entry palette
and a rigid transform placing it in the world. This is the only geometry the
renderer draws.

`VoxelGrid` depends on nothing but the standard library and
[math](../core/math.md), so it can be built and tested without a window or a
graphics device.

Grids are created with
[`Scene::create_voxel_grid`](../scene/scene.md). A scene may hold up to 64, and
shadow and occlusion rays cross between them.

## Layout

- A voxel is `voxel_size_meters`, which is 0.1 m.
- Voxel `(x, y, z)` occupies the grid-space box from `v * 0.1` to
  `(v + 1) * 0.1`, mapped to the world by `transform()`. With the default
  identity basis that is `origin + v * 0.1` to `origin + (v + 1) * 0.1`.
- Cells are stored x-fastest: `index = x + dims.x * (y + dims.y * z)`.
- Material 0 is empty. Materials 1 to 255 index the palette.

## Constants

| Constant | Value | Meaning |
| --- | --- | --- |
| `voxel_size_meters` | `0.1F` | Edge length of one voxel. |
| `max_dim` | `256` | Largest allowed dimension on any axis. |
| `palette_size` | `256` | Palette entries per grid. |

## Types

| Type | Fields |
| --- | --- |
| `MaterialId` | `std::uint8_t`. 0 is empty. |
| `Material` | Linear `color`, `density` in kg/m³, `strength` in Pa, and contact `friction`, `restitution`, and `rolling_resistance`. |
| `GridDims` | `std::uint32_t x, y, z` |
| `VoxelCoord` | `std::uint32_t x, y, z` |
| `VoxelBox` | `VoxelCoord min, max`, both inclusive. |

## Construction

```cpp
explicit VoxelGrid(GridDims dims, Vec3 origin = {});
```

Throws `std::invalid_argument` when any dimension is 0 or above `max_dim`. All
cells start empty and every palette entry starts white with a density of 1000
kg/m³ and infinite strength. Infinite strength preserves the non-destructible
behavior of existing content.

## Reading and writing

| Method | Notes |
| --- | --- |
| `GridDims dims() const noexcept` | |
| `Vec3 origin() const noexcept` / `void set_origin(Vec3)` | Shortcut for the transform origin. |
| `const Transform& transform() const noexcept` / `void set_transform(const Transform&)` | Rigid pose of the grid. A rigid body with `set_voxel_grid` writes this after every step. Setting an unchanged value is a no-op. |
| `bool contains(VoxelCoord) const noexcept` | |
| `MaterialId at(VoxelCoord) const` | Throws `std::out_of_range` outside the grid. |
| `void set(VoxelCoord, MaterialId)` | Throws `std::out_of_range` outside the grid. |
| `void fill(VoxelBox box, MaterialId)` | Inclusive on both corners. Throws `std::out_of_range` when a corner is outside, `std::invalid_argument` when `max` is below `min` on any axis. |
| `void set_material(MaterialId, Material) noexcept` | Palette entry. Index 0 is storable but never drawn. |
| `const Material& material(MaterialId) const noexcept` | |

## Bulk access

| Method | Returns |
| --- | --- |
| `std::span<const MaterialId> materials() const noexcept` | All cells, x-fastest. |
| `std::span<const Material> palette() const noexcept` | Always 256 entries. |
| `std::uint64_t version() const noexcept` | Starts at 1, increases on every content mutation. |
| `std::uint64_t transform_version() const noexcept` | Starts at 1, increases when the transform changes. |

`version()` is how the renderer knows a grid's cells or palette changed. It
advances on `set`, `fill` and `set_material`, and triggers a re-upload of the
voxel data. `transform_version()` advances on `set_origin` and
`set_transform`, and only re-uploads the grid table, so a moving body is
cheap. Compare either for inequality rather than counting.

## Example

```cpp
const voxel::VoxelGridHandle handle =
    scene.create_voxel_grid(voxel::GridDims{16, 8, 16});
voxel::VoxelGrid& grid = scene.voxel_grid(handle);

grid.set_material(1, voxel::Material{voxel::Color{0.55F, 0.55F, 0.58F}});
grid.set_material(2, voxel::Material{voxel::Color{0.95F, 0.50F, 0.10F}});

grid.fill(voxel::VoxelBox{voxel::VoxelCoord{0, 0, 0},
                          voxel::VoxelCoord{15, 0, 15}},
          1);
grid.fill(voxel::VoxelBox{voxel::VoxelCoord{6, 1, 6},
                          voxel::VoxelCoord{8, 3, 8}},
          2);
```

That builds a 1.6 m square floor with a 0.3 m cube on it.

See also: [Scene](../scene/scene.md), [Math](../core/math.md),
[Voxel body](voxel-body.md), [Conventions](../../conventions.md).
