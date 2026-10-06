# Voxel body

```rust
use voxel_engine::grid::{Color, Dims, Material};
use voxel_stage::{BodyKind, Break, VoxelBodyConfig, VoxelBodySplit};
```

After `Scene::step_physics`, `Scene::voxel_body_splits()` describes the latest
destruction split. Each `VoxelBodySplit` identifies the source entity
(`source`), the piece entity (`piece`) and body (`body`), and whether that piece
retained the original source (`retained_source`). The same splits appear in
order as `VoxelBodySplit` entries in the
[scene change](../scene/scene-change.md) stream, next to the entity and
component changes the split caused.

A voxel body binds one [`Grid`](voxel-grid.md) to one physics body. It is the engine's
destructible object: impacts can remove failed cells, split disconnected cells,
and create more ordinary voxel bodies. There is no separate debris or fragment
lifecycle.

Because it is composite, a voxel body occupies its entity's voxel grid slot and
its single physics body slot as well as its own. It can therefore only attach to
an entity that has none of the three, and while it lives that entity accepts no
separate voxel grid, rigid body, or static body. `Scene::find_voxel_grid`,
`find_rigid_body`, and `find_static_body` on its entity return the objects it
owns. Destroying the grid or the physics body destroys the whole voxel body, and
destroying the voxel body destroys both; either way the entity survives with
those slots cleared. See [Entity](../scene/entity.md).

## Creation

`VoxelBodyConfig` contains `dims`, whether the body is a `BodyKind::Static`,
`Dynamic` or `Kinematic` `kind`, and `anchor_below`. The body takes its world
transform from its entity. For a body that
is not dynamic, each six-neighbor-connected component containing any cell whose
local y coordinate is at or below `anchor_below` keeps the source kind after a
split. Other components become dynamic. The default of -1 anchors nothing.

A `Kinematic` body is a [static body](../physics/static-body.md) in kinematic
mode: it is posed from its entity transform every step, is never pushed, and
carries and pushes what it touches at the velocity that pose change implies.
Animate the entity, or drive its transform from a behaviour, and the body
follows; that is what a moving platform, a door or a swung weapon is. Pieces
that break off a kinematic body leave with its velocity at the moment of the
impact.

`create_voxel_body(entity, config)` attaches a body to an entity and
`create_voxel_body_at(config, transform)` makes the entity too; both return
`Result<Handle, StageError>`.

```rust
let wall = scene.create_voxel_body_at(
    VoxelBodyConfig { dims: Dims { x: 32, y: 24, z: 4 }, kind: BodyKind::Static, anchor_below: 0 },
    Transform::IDENTITY,
)?;
let grid_handle = scene.voxel_body_grid(wall).expect("body has a grid");
let grid = scene.voxel_grid_mut(grid_handle).expect("grid exists");
grid.set_material(1, Material {
    color: Color { r: 0.5, g: 0.3, b: 0.15 },
    density: 700.0,
    strength: 2.0e6,
    ..Material::default()
});
```

The material density drives generated collider mass. Strength is the local
failure stress in pascals. Infinite strength is indestructible.

## Simulation

`Scene::step_physics` rebuilds dirty box colliders, advances physics,
then processes impacts. Only impacts whose pre-solve closing speed reaches
`minimum_impact_speed` cause damage. Peak solved normal impulse is converted to
force over the fixed step and distributed with a radial falloff. Contributions
from the step accumulate before cells fail.

A split that turns a static voxel body dynamic replaces its static body with a
rigid body and updates its entity's physics body slot. Each piece that leaves a
body gets its own entity, which owns that piece's grid and physics body under
the same rules. When nothing remains to retain, the source voxel body, grid and
physics body are destroyed and their entity keeps only its other components.

Connectivity uses voxel faces only. Edge and corner contact do not connect
cells. Each failed cell is conserved as a one-voxel dynamic body because its
bonds have failed; remaining disconnected components also become voxel bodies.
Dynamic pieces inherit their source motion. Pieces released from static
geometry receive the impact impulse.

`DestructionSettings` (`destruction_settings()` and `destruction_settings_mut()`)
has `enabled`, `minimum_impact_speed`, `stress_falloff_radius` and
`maximum_damage_radius`; the defaults are `true`, 2.0, 0.15 and 0.4.
`DestructionStats` (`destruction_stats()`) reports `impacts` accepted,
`failed_voxels` and `bodies_created` by the latest step.

```rust
pub struct Break {
    pub entity: Handle,
    pub body: Handle,
    pub position: Vec3,
    pub velocity: Vec3,
    pub material: u8,
    pub color: Color,
}
```

`Scene::voxel_breaks()` lists every voxel that failed in the latest step: the
body and entity it broke from, its centre in world space, the velocity of the
body at that point, its material id and palette colour. It is cleared at the
start of each step and holds at most 4096 entries. The
engine does nothing with it; it is there for a game to react to, such as
emitting debris with the particle emitter's `emit` in the voxel's colour, with the
material's type deciding what kind.

Destruction never destroys an entity, only its components, so an entity queued
for destruction keeps splitting and simulating until the flush.

A voxel body on an entity that is inactive in the hierarchy is not simulated at
all, so it never takes impacts and never splits; its grid and colliders are
kept and it resumes unchanged when the entity is reactivated. Each piece entity
a split does create inherits the source entity's groups and its derived active
state. See [Entity](../scene/entity.md).

See also: [Voxel grid](voxel-grid.md), [Scene](../scene/scene.md),
[Scene change](../scene/scene-change.md),
[Physics world](../physics/physics-world.md).
