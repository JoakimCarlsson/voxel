# Physics material

```rust
use voxel_engine::physics::material::Material;
```

The surface and bulk properties of one [box shape](box-shape.md).

| Field | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `density: f32` | `1000` | kg/m³ | Mass per volume. Multiplied by the box volume to give the shape's mass. Ignored on static bodies. |
| `friction: f32` | `0.6` | | Coulomb friction coefficient. |
| `restitution: f32` | `0` | | Bounciness; 0 stops dead, 1 returns the approach speed. |
| `rolling_resistance: f32` | `0` | | Resistance to rolling. |

`material::clamped(density, friction, restitution, rolling_resistance)` builds
a material from authored values, raising density to at least `0.001` and the
other three to at least 0.

Voxel bodies take these values from the voxel [material](../voxel/material.md)
of each cell, so a game normally sets them through the grid palette rather than
here.

See also: [Box shape](box-shape.md), [Physics world](physics-world.md).
