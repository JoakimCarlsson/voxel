# Prefab

```cpp
#include <voxel/prefab.hpp>
#include <voxel/prefab_file.hpp>
```

A reusable asset composing several `.vox` models, lights, named locations and
other prefabs into one thing that can be instantiated many times. It is stored
as a binary `.fab` file.

A prefab is **data, not scene objects**. It holds no handles and touches no
`Scene`; [Prefab instance](prefab-instance.md) turns one into live geometry.
`prefab.hpp` therefore depends only on the standard library,
[math](../core/math.md) and [Vox model](vox-model.md), and stays testable
without a window or a graphics device.

## Layout

Nodes are a **flat array with parent indices**, not a tree, kept in pre-order so
a parent always precedes its children. That is what lets instantiation be a
single forward pass with no fix-up phase, and it makes the file format a plain
sequence of records.

- `parent` is `-1` for a root, otherwise an index into `nodes()`.
- A node's `transform` is **relative to its parent**, unlike
  [`VoxPlacement`](vox-model.md), whose transforms are absolute.
- `add_node` enforces the invariant: it throws if `parent` is neither `-1` nor
  an index already added. `set_node` throws unless `parent` still precedes the
  node.
- There is no scale. `voxel_size_meters` is fixed and the renderer inverts a
  grid's basis by transposing it, so a prefab transform must stay a rotation and
  a translation.

## Types

| Type | Fields |
| --- | --- |
| `PrefabNodeKind` | `Group`, `Vox`, `Light`, `Location`, `Instance`, `Camera` |
| `PrefabBodyKind` | `None`, `Static`, `Dynamic` |
| `PrefabLightKind` | `Directional`, `Point`, `Spot` |
| `PrefabVox` | `std::string file, object`, `PrefabBodyKind body`, `std::int32_t anchor_below` |
| `PrefabLight` | `PrefabLightKind kind`, `Color color`, `float energy, range, spot_angle_degrees, spot_angle_blend, size, angular_size`, `bool shadow` |
| `PrefabCamera` | `ProjectionMode mode`, `KeepAspect keep_aspect`, `float fov_degrees, size, z_near, z_far, h_offset, v_offset`, `bool current` |
| `PrefabNode` | `std::string name`, `Transform transform`, `std::int32_t parent`, `PrefabNodeKind kind`, `PrefabVox vox`, `PrefabLight light`, `PrefabCamera camera`, `std::string instance` |

What each kind uses:

| Kind | Meaning |
| --- | --- |
| `Group` | Transform only. Creates nothing; it exists to place its children. |
| `Vox` | One named model from `vox.file`. `vox.body` decides whether it becomes a bare grid, a static body or a dynamic one, and `vox.anchor_below` is the static anchor described in [Voxel body](voxel-body.md). |
| `Light` | A directional, point or spot light built from `light`. |
| `Location` | A named empty transform a game can query after instantiation: an attach point, a spawn point, a muzzle. Creates nothing. |
| `Instance` | Another prefab, addressed by asset path in `instance`, composed in at this node's transform. |
| `Camera` | A camera built from `camera`. The node's transform places it. `camera.current` marks it as the one a running game renders from, which only takes effect when `PrefabInstanceConfig::activate_camera` is set, so the editor viewport is never hijacked. |

An empty `vox.object` selects the file's first model.

## Building

| Method | Notes |
| --- | --- |
| `std::span<const PrefabNode> nodes() const noexcept` | |
| `std::int32_t find(std::string_view) const noexcept` | Index of the first node with that name, or `-1`. |
| `bool empty() const noexcept` | |
| `std::int32_t add_node(PrefabNode)` | Returns the new index. Throws `std::out_of_range` on a forward or invalid parent. |
| `void set_node(std::int32_t, PrefabNode)` | Replaces a node in place, for adjusting an imported prefab. Throws `std::out_of_range` on a bad index or a parent that no longer precedes it. |
| `void clear() noexcept` | |

`Prefab` and `PrefabNode` both compare with `==`, which is what makes the file
format round-trip testable.

## Importing from a vox file

```cpp
[[nodiscard]] Prefab prefab_from_vox(const VoxModel& model,
                                     std::string_view file);
```

Converts a `.vox` scene graph into a prefab: a `root` group plus one `Vox` node
per placed model, each referencing `file` by asset-relative path and starting as
`Static`. Because it reads the file's own placements, geometry laid out in
MagicaVoxel arrives already assembled. Adjust the result with `set_node` and add
lights, locations and nesting with `add_node`.

## The .fab file

```cpp
[[nodiscard]] std::vector<std::byte> write_prefab(const Prefab& prefab);
[[nodiscard]] Prefab read_prefab(std::span<const std::byte> bytes);

void save_prefab(const Prefab& prefab, const std::filesystem::path& path);
[[nodiscard]] Prefab load_prefab(const std::filesystem::path& path);
```

A `.fab` is binary, because nothing hand-writes one. Layout: the magic number
`VFAB`, a `std::uint32_t` version, the node count, then an interned string table
— a prefab repeats one `.vox` path once per part, so interning is what keeps the
file small — followed by one fixed-width little-endian record per node.

`read_prefab` throws `std::runtime_error` for a bad magic number, an
unsupported version, a truncated file or an out-of-range string index.
`save_prefab` creates missing parent directories and throws on write failure.
Byte buffers are exposed alongside the paths so the format stays testable
without touching a filesystem.

## Example

```cpp
voxel::Prefab cabin = voxel::prefab_from_vox(
    assets.vox_model("vox/cabin.vox"), "vox/cabin.vox");

const std::int32_t door = cabin.find("door");
voxel::PrefabNode swinging = cabin.nodes()[door];
swinging.vox.body = voxel::PrefabBodyKind::Dynamic;
cabin.set_node(door, std::move(swinging));

voxel::PrefabNode porch{};
porch.name = "porch_light";
porch.parent = cabin.find("root");
porch.kind = voxel::PrefabNodeKind::Light;
porch.light.color = voxel::Color{1.0F, 0.78F, 0.55F};
porch.light.range = 5.0F;
porch.transform.origin = voxel::Vec3{2.9F, 2.3F, 0.0F};
static_cast<void>(cabin.add_node(std::move(porch)));

voxel::save_prefab(cabin, "prefab/cabin.fab");
```

That imports a cabin authored in MagicaVoxel, makes its door a dynamic body,
hangs a warm light over the entrance, and writes the asset.

See also: [Prefab instance](prefab-instance.md),
[Vox model](vox-model.md), [Asset library](../asset-library.md),
[Voxel body](voxel-body.md), [Scene](../scene/scene.md).
