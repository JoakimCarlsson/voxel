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
`Dynamic` or `Kinematic` `kind`, `anchor_below` and `anchor_sides`. The body
takes its world transform from its entity. For a body that
is not dynamic, each six-neighbor-connected component containing any cell whose
local y coordinate is at or below `anchor_below` keeps the source kind after a
split. Other components become dynamic. An `anchor_below` of -1 anchors nothing.

`anchor_sides: bool` also anchors every component with a cell on one of the
four vertical faces of the grid: `x == 0`, `x == dims.x - 1`, `z == 0` or
`z == dims.z - 1`. It is for terrain made of static bodies side by side, where
ground dug under inside one body is still joined to the ground of the body
beside it: each body is analysed alone, so without it such a roof counts as
loose and falls. With `false` only `anchor_below` anchors. The flag belongs to
the body it was given to, which keeps it through every split; a piece that
becomes a body of its own has a grid cut to its cells and is never held at its
sides, so an anchored piece that separates from the retained part stays static
only until a later split of that piece.

A `Kinematic` body is a [static body](../physics/static-body.md) in kinematic
mode: it is posed from its entity transform every step, is never pushed, and
carries and pushes what it touches at the velocity that pose change implies.
Animate the entity, or drive its transform from a behaviour, and the body
follows; that is what a moving platform, a door or a swung weapon is. Pieces
that break off a kinematic body leave with its velocity at the moment of the
impact.

`create_voxel_body(entity, config)` attaches a body to an entity and
`create_voxel_body_at(config, transform)` makes the entity too; both return
`Result<Handle, StageError>`. A body that appears while the game runs, such
as streamed terrain, is better made from a
[voxel body blueprint](voxel-body-blueprint.md) built on a worker thread:
`create_voxel_body_from_blueprint_at(config, blueprint, transform)` and
`create_voxel_body_from_blueprint(entity, config, blueprint)` make the same
body without reading a voxel on the scene's thread.

```rust
let wall = scene.create_voxel_body_at(
    VoxelBodyConfig {
        dims: Dims { x: 32, y: 24, z: 4 },
        kind: BodyKind::Static,
        anchor_below: 0,
        anchor_sides: false,
    },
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
then processes impacts, blows and holes. Only impacts whose pre-solve closing
speed reaches `minimum_impact_speed` cause damage. Peak solved normal impulse
is converted to force over the fixed step and distributed with a radial
falloff. Contributions from the step accumulate before cells fail.

What breaks is a ragged ball, not a smooth one: the distance of a cell from
the hit is warped by a fixed wobble of its direction, so an edge looks rough
and the same hit leaves the same edge. The failed cells within 0.185 m
(`voxel_engine::grid::RIM_METERS`) of the edge of what broke are pulverised:
they are reported as breaks and become no body. The cells deeper in come away
as debris, cut apart by up to eight planes of random direction, two for each
metre the debris reaches from its middle, whose cells are pulverised as well.
A light hit therefore chips voxels away, and a heavy one leaves a hole with a
few chunks in it.

A collision also crushes both bodies with the energy it loses, half the
impulse times the closing speed. Each voxel takes its material's strength
times its volume, and the weaker material of the two takes the larger share.
The smaller body is crushed inwards from the contact, a layer off the face
that struck, until the energy is spent or 6 m
(`voxel_engine::grid::MAXIMUM_CRUSH_REACH`) from the contact. The larger one
is crushed only where the smaller is in its way, a ragged hole of the size of
what struck it. When what was struck gives way with energy to spare, the
bodies get that share of their closing speed back, so a heavy piece goes on
through the floor it broke and a boulder through wall after wall. A piece
that falls far is crushed where it lands and stays whole behind that; one
that rests is not crushed. Crushed voxels come away as debris, cracked into
rubble. Static bodies are crushed too, and `enabled` is the only switch.

A static body that is held by `anchor_below` or `anchor_sides` also has to
carry itself. Once destruction has touched it, a coarse model of its grid is
asked whether every part can still pass its weight on to what holds the
body, pressed through what is below it or, far less, hung from or leaning on
what is beside it. The parts that cannot crack along the breaks first and
come away 0.4 s later, in chunks of about seven metres with breaks that
wander, and nothing else is touched: a hole in a wall or
a roof leaves the rest standing, and a building that loses the walls under
half of it loses that half. The body is measured as it was before the first
damage, so whatever a game builds stands until it is damaged. What rests on
such a body loads it, so a floor gives way under enough rubble, and a loose
body that lands hard is measured once as it lands and breaks where it cannot
bear being stopped. The work runs on a thread of its own and its breaks
follow from the steps alone; they come a tenth of a second to a second after
the damage that caused them. A scene with more than 500 dynamic voxel bodies
makes fewer and larger pieces of what breaks, and leaves small debris where
it is. [physics](../../physics.md) describes the model under Structural
integrity.

A split that turns a static voxel body dynamic replaces its static body with a
rigid body and updates its entity's physics body slot. Each piece that leaves a
body gets its own entity, which owns that piece's grid and physics body under
the same rules. When nothing remains to retain, the source voxel body, grid and
physics body are destroyed and their entity keeps only its other components.

Connectivity uses voxel faces only. Edge and corner contact do not connect
cells. Each face-connected group of debris becomes a dynamic voxel body;
remaining disconnected components also become voxel bodies. A group of fewer
than 5 voxels that would leave its body is pulverised instead and reported
as breaks. Dynamic pieces
inherit their source motion. Pieces an impact or a blow releases from static
geometry receive its impulse; pieces a hole cuts out start at rest. A dynamic
piece lighter than 1000 kg is also set spinning at 0.5 rad/s about an axis of
its own, so what breaks does not move as one.

A dynamic voxel body starts with an angular damping of 0.24 a second
(`VOXEL_BODY_ANGULAR_DAMP`), which leaves 0.996 of its spin after a step, so
debris tumbles to rest. Set another with
[`set_angular_damp`](../physics/rigid-body.md).

`DestructionSettings` (`destruction_settings()` and `destruction_settings_mut()`)
has `enabled`, `minimum_impact_speed`, `stress_falloff_radius` and
`maximum_damage_radius`; the defaults are `true`, 2.0, 0.15 and 0.4.
`DestructionStats` (`destruction_stats()`) reports `impacts` accepted,
`failed_voxels` and `bodies_created` by the latest step.

```rust
pub fn strike_voxels(&mut self, point: Vec3, direction: Vec3, impulse: f32, speed: f32)
```

Strikes the voxel bodies at a point of the world with nothing touching them,
as an explosion does. In the next physics step every voxel body within
`maximum_damage_radius` of the point takes the stress an impact of that
impulse there would leave, breaks where its material gives and sheds what
comes loose, which flies along `direction` at no more than `speed` metres a
second. A point in the air does nothing, and a body made in the last eight
steps is left alone. An explosion is many such blows
scattered through its radius: each breaks out a lump, so the debris is pieces
of what stood there.

```rust
pub fn make_hole(&mut self, point: Vec3, soft_radius: f32, medium_radius: f32, hard_radius: f32)
```

Carves a hole out of the voxel bodies at a point of the world, as an explosion
or a tool does. In the next physics step every voxel body the hole reaches
loses a ragged ball of cells about `point`. Materials go by their
[hardness class](material.md): class 0 within `soft_radius` metres, class 1
within `medium_radius`, class 2 within `hard_radius`, and class 3 and every
material of infinite strength nowhere. The soft radius is at most 5 m
(`voxel_engine::grid::MAXIMUM_HOLE_RADIUS`) and each harder radius at most the
one before it. A sledgehammer is a small soft radius alone; an explosion of
radius `r` is `make_hole(point, r, 0.85 * r, 0.6 * r)`.

The cells within 0.185 m inside each of the three radii are pulverised and the
rest come away as cracked chunks, as described under Simulation. A hole
applies no impulse: the chunks start with the motion of the body they were cut
from, so push them with the rigid bodies' own velocities if they should fly.
Unlike impacts and blows, a hole also carves bodies made in the last eight
steps. A point in the air does nothing. `DestructionStats::impacts` counts each
hole once.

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
