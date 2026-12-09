# Static body

```rust
use voxel_engine::physics::body::{Static, StaticHandle};
```

An immovable collider: floors, walls and anything else rigid bodies rest on.
It has a pose and a set of [box shapes](box-shape.md) but no mass, velocity or
forces.

A game creates bodies with
[`Scene::create_static_body`](../scene/scene.md), which makes an entity for it,
or `create_static_body_on(entity)`, and addresses them through the scene's
`Handle`. `Scene::static_body(handle)` returns `Option<&Static>` and
`Scene::static_body_mut(handle)` returns `Option<&mut Static>`. Static bodies
never collide with each other, and the broadphase never tests a static pair.

A `Static` is plain state owned by the world; its setters record the change for
the next step, and the step refreshes the velocities of kinematic bodies.

## Shapes

| Method | Notes |
| --- | --- |
| `add_box(&mut self, &Cuboid) -> shape::Index` | Half extents below 1 mm are clamped up. `material.density` is ignored. |
| `remove_shape(&mut self, shape::Index) -> Result<(), body::Error>` | `ShapeIndexOutOfRange` for a bad index. |
| `clear_shapes(&mut self)` | |
| `shape_count(&self) -> usize` | |
| `box_shape(&self, shape::Index) -> Result<&Cuboid, body::Error>` | `ShapeIndexOutOfRange` for a bad index. |
| `boxes(&self) -> &[Cuboid]` | |
| `patch_voxels(&mut self, shape::Index, changed: &[([u32; 3], [u32; 3])], patch: impl FnOnce(&mut VoxelCollision)) -> Result<(), body::Error>` | Changes cells of a voxel shape in place. `ShapeIndexOutOfRange` when there is no voxel shape at the index. |
| `replace_voxels(&mut self, shape::Index, voxels: Arc<VoxelCollision>, changed: &[([u32; 3], [u32; 3])]) -> Result<Arc<VoxelCollision>, body::Error>` | Replaces the collision data of a voxel shape, keeping the shape. `ShapeIndexOutOfRange` when there is no voxel shape at the index. |

## Pose

| Method | Default | Notes |
| --- | --- | --- |
| `set_transform(&mut self, &Transform)` | identity | Re-orthonormalized through a quaternion. |
| `set_position(&mut self, Vec3)` | origin | |
| `set_rotation(&mut self, Quat)` | identity | |

Getters: `transform`, `position`, `rotation`.

Moving a static body or changing its shapes re-inserts it into the broadphase
at the next step, drops its contacts and wakes every rigid body that was
touching it. Static bodies are meant to move rarely; a body that moves every
frame is kinematic instead.

`patch_voxels` is the exception, and what the scene uses when a static voxel
body is chipped. `patch` brings the collision data up to date without
changing the extent of the grid, and `changed` are boxes of cells, lowest
cell through highest, that hold every cell it changes. The shape, its
broadphase proxy and its contacts stay. At the next step only the contacts of
rigid shapes whose bounds reach a changed box have their manifolds rebuilt,
and only those bodies are woken, so rubble asleep at one end of a building
stays asleep while the other end is shot at.

`replace_voxels` does the same with collision data that was made elsewhere,
as on another thread while the world was stepped with the old: it must have
the extent of the data it replaces and differ from it only inside the boxes
of `changed`. It returns the data the shape had.

## Kinematic motion

| Method | Default | Notes |
| --- | --- | --- |
| `set_kinematic(&mut self, bool)`, `kinematic(&self) -> bool` | `false` | The body is posed by its owner every step instead of teleported. |
| `linear_velocity(&self) -> Vec3` | zero | Derived from the pose change over the last step. |
| `angular_velocity(&self) -> Vec3` | zero | Derived from the rotation change over the last step. |
| `moving(&self) -> bool` | `false` | Either velocity is nonzero. |

A kinematic body still has infinite mass and is never pushed, but the step
derives its velocity from the pose it was given and feeds that velocity to the
contact solver, so it pushes and carries rigid bodies instead of teleporting
through them. Its proxies move within their fat bounds rather than being
rebuilt, so contacts, warm starting and contact events survive the motion, and
every rigid body touching a moving kinematic body is woken before collision.
This is what an animated platform, a door or a weapon collider held by a hand
should be.

Setting the pose of a kinematic body moves it at once, so queries and the
broadphase always see where it is; the step turns the change since the previous
step into the velocity above. The first pose after `set_kinematic(true)`, and
any pose set while the body is not simulated, is a teleport with zero velocity.
A body whose owner stops posing it reports zero velocity again after one
step.

## Simulation

| Method | Default | Notes |
| --- | --- | --- |
| `set_simulated(&mut self, bool)`, `simulated(&self) -> bool` | `true` | `false` takes the body out of the step entirely. |

A body that is not simulated has no broad-phase proxies, so nothing collides
with it, no ray cast hits it, and `Stats::static_bodies` does
not count it. Its transform and shapes are kept, and clearing the flag drops
its contacts and wakes the rigid bodies that were resting on it, exactly as
moving it would. [`Scene`](../scene/scene.md) drives this flag from the owning
entity's `active_in_hierarchy` state.

## Example

```rust
let ground = scene.create_static_body()?;
let half = Vec3::new(0.8, 0.05, 0.8);
let mut slab = Cuboid::default();
slab.half_extents = half;
slab.transform.origin = half;
scene
    .static_body_mut(ground)
    .expect("body was just created")
    .add_box(&slab);
```

That collider matches a 16 x 1 x 16 voxel floor grid at the origin.

See also: [Rigid body](rigid-body.md), [Box shape](box-shape.md),
[Physics world](physics-world.md).
