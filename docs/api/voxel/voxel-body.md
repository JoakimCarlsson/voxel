# Voxel body

After `Scene::step_physics`, `Scene::voxel_body_splits()` describes the latest
destruction split. Each `VoxelBodySplit` identifies the source entity, the
piece entity and body, and whether that piece retained the original source.

```cpp
#include <voxel/voxel_body.hpp>
#include <voxel/scene.hpp>
```

A voxel body binds one `VoxelGrid` to one physics body. It is the engine's
destructible object: impacts can remove failed cells, split disconnected cells,
and create more ordinary voxel bodies. There is no separate debris or fragment
lifecycle.

## Creation

`VoxelBodyConfig` contains grid dimensions, its world transform, whether it
starts `Static` or `Dynamic`, and `anchor_below`. For a static body, each
six-neighbor-connected component containing any cell whose local y coordinate
is at or below `anchor_below` remains static after a split. Other components
become dynamic. The default of -1 anchors nothing.

```cpp
const voxel::VoxelBodyHandle wall = scene.create_voxel_body({
    voxel::GridDims{32, 24, 4}, {}, voxel::VoxelBodyKind::Static, 0});
voxel::VoxelGrid& grid = scene.voxel_grid(scene.voxel_body_grid(wall));
grid.set_material(1, voxel::Material{
                         voxel::Color{0.5F, 0.3F, 0.15F},
                         700.0F,
                         2.0e6F});
```

The material density drives generated collider mass. Strength is the local
failure stress in pascals. Infinite strength is indestructible.

## Simulation

`Scene::step_physics` rebuilds dirty greedy-box colliders, advances physics,
then processes impacts. Only impacts whose pre-solve closing speed reaches
`minimum_impact_speed` cause damage. Peak solved normal impulse is converted to
force over the fixed step and distributed with a radial falloff. Contributions
from the step accumulate before cells fail.

Connectivity uses voxel faces only. Edge and corner contact do not connect
cells. Each failed cell is conserved as a one-voxel dynamic body because its
bonds have failed; remaining disconnected components also become voxel bodies.
Dynamic pieces inherit their source motion. Pieces released from static
geometry receive the impact impulse.

`DestructionSettings` exposes enablement, minimum impact speed, stress falloff
radius, and maximum damage radius. `DestructionStats` reports accepted impacts,
failed voxels, and bodies created by the latest step.

See also: [Voxel grid](voxel-grid.md), [Scene](../scene/scene.md),
[Physics world](../physics/physics-world.md).
