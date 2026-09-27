# Material

```cpp
#include <voxel/material.hpp>
```

What a voxel is made of: its colour and shading properties, and the physical
behaviour the physics and destruction systems read from it. A voxel is a single
`MaterialId` byte, so a grid can hold 255 distinct materials in one byte per
cell.

The **palette slot decides the material type**. Index 9 is always foliage no
matter what colour is stored there. `material_type` is therefore a pure
function of the id, not a stored field, and `default_material` gives every slot
sensible physics before an author touches it.

`material.hpp` depends on nothing but the standard library and
[math](../core/math.md), so it can be built and tested without a window or a
graphics device.

## Layout

Material 0 is empty. Materials 1 to 255 fall in contiguous bands:

| Range | Type | Density kg/m³ | Strength | Roughness | Metallic |
| --- | --- | --- | --- | --- | --- |
| 0 | `Empty` | — | — | — | — |
| 1–8 | `Unphysical` | 0 | ∞ | 1.00 | 0 |
| 9–16 | `Foliage` | 200 | 20 kPa | 0.90 | 0 |
| 17–24 | `Glass` | 2500 | 40 kPa | 0.05 | 0 |
| 25–32 | `Ice` | 900 | 60 kPa | 0.20 | 0 |
| 33–48 | `Plastic` | 1000 | 120 kPa | 0.40 | 0 |
| 49–72 | `Wood` | 600 | 250 kPa | 0.80 | 0 |
| 73–88 | `Dirt` | 1500 | 150 kPa | 1.00 | 0 |
| 89–112 | `Plaster` | 1200 | 200 kPa | 0.95 | 0 |
| 113–136 | `Brick` | 1900 | 600 kPa | 0.90 | 0 |
| 137–168 | `Concrete` | 2400 | 1.2 MPa | 0.85 | 0 |
| 169–184 | `WeakMetal` | 7000 | 900 kPa | 0.50 | 1 |
| 185–208 | `HardMetal` | 7800 | 4 MPa | 0.35 | 1 |
| 209–224 | `HeavyMetal` | 7900 | 12 MPa | 0.30 | 1 |
| 225–248 | `Rock` | 2700 | 2 MPa | 0.95 | 0 |
| 249–255 | `Unbreakable` | 2400 | ∞ | 0.90 | 0 |

A band is wide enough to hold several shades of the same material, which is what
the extra slots are for: paint eight greens into the foliage band and they all
behave as foliage.

`Unphysical` renders but gets no collider. `build_voxel_colliders` skips it the
same way it skips material 0, so it is the band for decoration that must not
push anything around.

### Strengths are calibrated, not physical

Destruction compares accumulated stress against `strength`. That stress is
`(impulse / fixed_step) / voxel_area` in pascals, and at this voxel scale it
lands in the hundreds of kilopascals. Real material strengths — concrete is
about 25 MPa — would make everything indestructible, so the table is ordered
relative to the engine's own stress scale rather than to a materials handbook.
Densities are physical, because they feed mass properties directly.

## Constants

| Constant | Value | Meaning |
| --- | --- | --- |
| `material_type_count` | `16` | Number of `MaterialType` values, `Empty` included. |
| `material_bands` | 15 entries | `{last, type}` pairs, ordered, ending at 255. |

## Types

| Type | Fields |
| --- | --- |
| `MaterialId` | `std::uint8_t`. 0 is empty. |
| `MaterialType` | `Empty`, `Unphysical`, `Foliage`, `Glass`, `Ice`, `Plastic`, `Wood`, `Dirt`, `Plaster`, `Brick`, `Concrete`, `WeakMetal`, `HardMetal`, `HeavyMetal`, `Rock`, `Unbreakable`. |
| `MaterialBand` | `MaterialId last`, `MaterialType type`. The inclusive upper bound of a band. |
| `Material` | Linear `color`, `density` in kg/m³, `strength` in Pa, contact `friction`, `restitution` and `rolling_resistance`, then `emissive`, `roughness`, `metallic` and `transmission`. |

The shading fields are last in `Material` so that existing positional
aggregate initialisation keeps its meaning. Prefer `default_material` and then
assign the fields you care about.

## Functions

| Function | Notes |
| --- | --- |
| `constexpr MaterialType material_type(MaterialId)` | The band an id falls in. Usable in `static_assert`. |
| `constexpr bool material_is_solid(MaterialId)` | False for `Empty` and `Unphysical`, which get no collider. |
| `constexpr Material material_preset(MaterialType)` | The table row for a type. |
| `constexpr Material default_material(MaterialId)` | `material_preset(material_type(id))`. |
| `constexpr MaterialId material_band_first(MaterialType)` | First id in a band, 0 if the type has none. |
| `constexpr const char* material_type_name(MaterialType)` | Lower-case name, for user interface and logs. |

## Shading

`color` is linear, and is what the palette uploads as albedo.

`emissive` scales `color` into the frame before exposure and tonemapping, so a
value above 1 gives a light-emitting surface. It does not light anything else —
it is not a light source, only a bright surface.

`roughness` and `metallic` drive a GGX specular lobe. Metals take `color` as
their normal-incidence reflectance; dielectrics use 0.04. A roughness-aware
Schlick Fresnel term raises reflectance at grazing angles without making rough
surfaces look polished, and reduces dielectric diffuse energy.

`transmission` is the fraction of light carried through a surface, from 0
(opaque) to 1 (fully transmissive). Glass defaults to 0.85. The primary pass
sees through transmissive voxels to shade the opaque scene behind them. The
composite then blends the nearest glass surface over that scene with its colour
and Fresnel reflection. Shadow and ambient-occlusion rays ignore transmissive
voxels. This approximation supports one visible glass layer per pixel and does
not refract the view. See [Rendering](../../rendering.md).

## Example

```cpp
constexpr voxel::MaterialId wood =
    voxel::material_band_first(voxel::MaterialType::Wood);
constexpr voxel::MaterialId lamp = wood + 1;

voxel::VoxelGrid& grid = scene.voxel_grid(handle);

voxel::Material stained = voxel::default_material(wood);
stained.color = voxel::Color{0.42F, 0.26F, 0.12F};
grid.set_material(wood, stained);

voxel::Material glowing = voxel::default_material(lamp);
glowing.color = voxel::Color{1.0F, 0.55F, 0.15F};
glowing.emissive = 4.0F;
grid.set_material(lamp, glowing);
```

Both ids are in the wood band, so both weigh 600 kg/m³ and break at 250 kPa. The
second one glows.

See also: [Voxel grid](voxel-grid.md), [Voxel body](voxel-body.md),
[Physics material](../physics/physics-material.md),
[Rendering](../../rendering.md), [Conventions](../../conventions.md).
