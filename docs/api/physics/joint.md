# Joint

```rust
use voxel_engine::physics::joint::{
    self, Body, Definition, Frame, Hinge, Kind, Motor, Spring, Weld,
};
```

A joint holds two bodies together: at a point and about an axis (a hinge),
or altogether (a weld). The first body is a [rigid body](rigid-body.md); the
second is a rigid body or a [static or kinematic body](static-body.md). The
world owns the joints and solves them with the contacts, so a joint and a
contact on the same body pull against each other in the same substep.

Joints are made, changed and removed through the
[physics world](physics-world.md), which a game reaches with
`Scene::physics_mut()`. The bodies are named by their typed handles. A
[voxel body](../voxel/voxel-body.md) has one of the two:

```rust
use voxel_engine::physics::body::{RigidHandle, StaticHandle};

let rigid = scene
    .voxel_body_rigid_body(body)
    .map(|handle| RigidHandle::new(handle.index, handle.generation));
let fixed = scene
    .voxel_body_static_body(body)
    .map(|handle| StaticHandle::new(handle.index, handle.generation));
```

## Frames

Each body carries a `Frame` of the joint in its own space, relative to its
origin (not its centre of mass): a `position` and a `rotation`. The joint
pulls the two frames together. A hinge turns about the z axis of the frames.

| Item | Notes |
| --- | --- |
| `Frame { position: Vec3, rotation: Quat }` | `Frame::default()` is the frame of the body itself. |
| `Frame::along(position, axis) -> Frame` | A frame at a point whose z axis runs along `axis`. |
| `frame.seen_from(origin, rotation) -> Frame` | A frame of the world as a body with that pose sees it. |

To join two bodies at a point of the world about an axis of the world, make
the frame once and let each body see it:

```rust
let world_frame = Frame::along(point, axis);
let a = scene.physics().rigid_body(first);
let b = scene.physics().rigid_body(second);
let definition = Definition {
    body_a: Body::Rigid(first),
    body_b: Body::Rigid(second),
    frame_a: world_frame.seen_from(a.position(), a.rotation()),
    frame_b: world_frame.seen_from(b.position(), b.rotation()),
    kind: Kind::Hinge(Hinge::default()),
    collide: false,
};
let hinge = scene.physics_mut().create_joint(&definition)?;
```

## Kinds

`Kind::Hinge(Hinge)` leaves the turn about the z axis of the frames free.
The angle of a hinge is how far the second frame is turned about that axis
from the first, between minus and plus half a turn.

| Field | Notes |
| --- | --- |
| `limit: Option<(f32, f32)>` | The lowest and the highest angle, in radians, each within `joint::LIMIT_REACH` (0.99 π). |
| `motor: Option<Motor>` | `Motor { speed, max_torque }` drives the second body to turn at `speed` radians a second about the axis relative to the first, with no more than `max_torque` newton metres. A speed of zero with some torque is a brake. |
| `spring: Option<Spring>` | `Spring { target, hertz, damping_ratio, max_torque }` pulls the hinge towards the angle `target`. A `hertz` of zero does nothing. |

`Kind::Weld(Weld)` leaves nothing free. With `Weld::default()` it is as
stiff as the solver makes it. `linear_hertz` and `angular_hertz`, with their
damping ratios, turn the part that keeps the origins together or the part
that keeps the orientations together into a spring.

What is not a spring is solved as a soft constraint of 60 Hz
(`joint::CONSTRAINT_HERTZ`) with a damping ratio of 2, lowered to a quarter
of the substep rate, as in Box3D.

## World methods

| Method | Notes |
| --- | --- |
| `create_joint(&mut self, &Definition) -> Result<joint::Handle, joint::Error>` | Both bodies wake. `Error::StaleBody` for a body that is gone, `FirstNotRigid`, `SameBody`, and `NotFinite` for a number that is not finite or negative where it may not be. |
| `destroy_joint(&mut self, joint::Handle) -> Result<(), StaleHandle>` | Both bodies wake and may collide again. |
| `has_joint(&self, joint::Handle) -> bool` | |
| `joint(&self, joint::Handle) -> Option<&Definition>` | |
| `joints(&self) -> &[joint::Handle]` | Insertion-swap order. |
| `set_joint_kind(&mut self, joint::Handle, Kind) -> Result<(), joint::Error>` | Replaces limits, motor and springs; the joint keeps what it has applied, and its bodies wake. This is how a motor is switched on, reversed or released. |
| `joint_angle(&self, joint::Handle) -> Option<f32>` | The angle of a hinge; `None` for a weld. |
| `joint_reaction(&self, joint::Handle) -> Option<(Vec3, Vec3)>` | The force and the torque the joint applied to its second body in the last substep, in the world. A game breaks a joint that carries too much by destroying it. |

## Behaviour

- With `collide: false` the two bodies of a joint do not collide with each
  other: the contacts between them are dropped when the joint is made and
  none are made while it lives. Parts of a machine that overlap at a hinge
  need this.
- A joint dies with either of its bodies. A voxel body whose physics body is
  replaced, as when a static one comes loose and turns dynamic, takes its
  joints with it; check `has_joint` after destruction.
- Two rigid bodies that share a joint are in one island, so they fall asleep
  and wake together. A body that is joined to a moving kinematic body is
  woken by it.
- A body that moves slowly is slowed further so that it can fall asleep,
  which drags on a hinge that turns slowly or a cart that creeps. Call
  `set_can_sleep(false)` on the rigid bodies of a machine while it is driven.
- A rigid body turns by at most an eighth of a turn in a step, so a wheel
  spins at no more than 7.5 turns a second at 60 steps a second.
- Joints are solved in the order of their slots on one thread, before the
  contacts of each solver stage. The result is the same bit for bit at every
  thread count.

See also: [Physics world](physics-world.md), [Rigid body](rigid-body.md),
[Static body](static-body.md), [physics](../../physics.md).
