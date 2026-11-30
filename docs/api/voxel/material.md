# Material

```rust
use voxel_engine::grid::{
    Color, Material, MaterialBand, MaterialType, default_material, material_band_first,
};
```

What a voxel is made of: its colour and shading properties, and the physical
behaviour the physics and destruction systems read from it. A voxel is a single
`u8` palette id, so a grid can hold 255 distinct materials in one byte per
cell.

The **palette slot decides the material type**. Index 9 is always foliage no
matter what colour is stored there. `material_type` is therefore a pure
function of the id, not a stored field, and `default_material` gives every slot
sensible physics before an author touches it.

Materials live in the `voxel_grid` crate, which depends only on
[math](../core/math.md), so they can be used and tested without a window or a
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

`Unphysical` renders but gets no collider. Collider generation skips it the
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
| `MATERIAL_TYPE_COUNT` | `16` | Number of `MaterialType` values, `Empty` included. |
| `MATERIAL_BANDS` | `[MaterialBand; 15]` | `{ last, kind }` entries, ordered, ending at 255. |

## Types

| Type | Fields |
| --- | --- |
| palette id | `u8`. 0 is empty. |
| `MaterialType` | `Empty`, `Unphysical`, `Foliage`, `Glass`, `Ice`, `Plastic`, `Wood`, `Dirt`, `Plaster`, `Brick`, `Concrete`, `WeakMetal`, `HardMetal`, `HeavyMetal`, `Rock`, `Unbreakable`. |
| `MaterialBand` | `last: u8`, `kind: MaterialType`. The inclusive upper bound of a band. |
| `Material` | Linear `color: Color`, `density` in kg/m³, `strength` in Pa, contact `friction`, `restitution` and `rolling_resistance`, then `emissive`, `roughness`, `metallic` and `transmission`, all `f32`. `Material::default()` is white, 1000 kg/m³, infinitely strong, friction 0.6. |
| `Color` | `r`, `g`, `b`: `f32`, linear. |

Prefer `default_material` and then assign the fields you care about, or use
struct update syntax with `..default_material(id)`.

## Functions

| Function | Notes |
| --- | --- |
| `material_type(id: u8) -> MaterialType` | The band an id falls in. |
| `material_is_solid(id: u8) -> bool` | False for `Empty` and `Unphysical`, which get no collider. |
| `material_preset(MaterialType) -> Material` | The table row for a type. |
| `default_material(id: u8) -> Material` | `material_preset(material_type(id))`. |
| `material_band_first(MaterialType) -> u8` | First id in a band, 0 if the type has none. |
| `material_type_name(MaterialType) -> &'static str` | Lower-case name, for user interface and logs. |
| `material_hardness(MaterialType) -> u8` | The class a hole removes the type by, 0 to `HARDNESS_UNBREAKABLE` (3). |

### Hardness

A hole carved with [`Scene::make_hole`](voxel-body.md) does not compare
stress with `strength`. It removes a material by the class of its band:

| Class | Types | Removed within |
| --- | --- | --- |
| 0 | `Foliage`, `Glass`, `Ice`, `Plastic`, `Wood`, `Dirt`, `Plaster` | the soft radius |
| 1 | `Brick`, `Concrete`, `WeakMetal` | the medium radius |
| 2 | `HardMetal` | the hard radius |
| 3 | `HeavyMetal`, `Rock`, `Unbreakable`, `Unphysical` | never |

A material whose `strength` is infinite is never removed, whatever its band.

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
(opaque) to 1 (fully transmissive). Glass defaults to 0.75. The primary pass
sees through transmissive voxels to shade the opaque scene behind them. The
composite then blends the nearest glass surface over that scene with its colour
and Fresnel reflection. Shadow and ambient-occlusion rays ignore transmissive
voxels. This approximation supports one visible glass layer per pixel and does
not refract the view. See [Rendering](../../rendering.md).

## Example

```rust
use voxel_engine::grid::{Color, MaterialType, default_material, material_band_first};

let wood = material_band_first(MaterialType::Wood);
let lamp = wood + 1;

let grid = scene.voxel_grid_mut(handle).expect("grid exists");

let mut stained = default_material(wood);
stained.color = Color { r: 0.42, g: 0.26, b: 0.12 };
grid.set_material(wood, stained);

let mut glowing = default_material(lamp);
glowing.color = Color { r: 1.0, g: 0.55, b: 0.15 };
glowing.emissive = 4.0;
grid.set_material(lamp, glowing);
```

Both ids are in the wood band, so both weigh 600 kg/m³ and break at 250 kPa. The
second one glows.

See also: [Voxel grid](voxel-grid.md), [Voxel body](voxel-body.md),
[Physics material](../physics/physics-material.md),
[Rendering](../../rendering.md).
