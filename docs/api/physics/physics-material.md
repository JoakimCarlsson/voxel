# Physics material

```cpp
#include <voxel/physics_material.hpp>
```

The surface and bulk properties of one [box shape](box-shape.md).

| Field | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `float density` | `1000` | kg/m³ | Mass per volume. Multiplied by the box volume to give the shape's mass. Ignored on static bodies. |
| `float friction` | `0.6` | | Coulomb friction coefficient. |
| `float restitution` | `0` | | Bounciness; 0 stops dead, 1 returns the approach speed. |
| `float rolling_resistance` | `0` | m | Limits angular impulse to this value times the normal impulse. It can hold a body against gravity's tipping torque, especially when the body is small. Leave it at zero for freely tumbling boxes; it is not a sleep or stability setting. |

When two shapes touch, the contact uses `sqrt(fa * fb)` for friction and
`max` for restitution and rolling resistance. Restitution only applies when the approach
speed exceeds `PhysicsSettings::restitution_threshold`, so resting contacts
never bounce.

There is one material today, the defaults above. The struct is where later
materials add strength or other per-voxel properties without changing the
body API.

See also: [Box shape](box-shape.md), [Physics world](physics-world.md).
