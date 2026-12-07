# Rigid body

```rust
use voxel_engine::physics::body::{Rigid, RigidHandle};
```

A dynamic body simulated by the [physics world](physics-world.md): it has
mass, falls under gravity, collides with other bodies and can be pushed around
with impulses and forces. Its collision volume is a set of
[box shapes](box-shape.md) in body space.

A game creates bodies with [`Scene::create_rigid_body`](../scene/scene.md),
which makes an entity for it, or `create_rigid_body_on(entity)`, and addresses
them through the scene's `Handle`. `Scene::rigid_body(handle)` returns
`Option<&Rigid>` and `Scene::rigid_body_mut(handle)` returns
`Option<&mut Rigid>`. A body with no shapes falls but collides with nothing.

A `Rigid` is plain state owned by the world. Setters record the change so the
next step sees it, and the world refreshes mass, inertia and island data when
it steps. A game does not construct one itself.

## Shapes

| Method | Notes |
| --- | --- |
| `add_box(&mut self, &Cuboid) -> shape::Index` | Returns the index of the new shape. Half extents below 1 mm are clamped up. Wakes the body. |
| `remove_shape(&mut self, shape::Index) -> Result<(), body::Error>` | `ShapeIndexOutOfRange` for a bad index. Later indices shift down by one. |
| `clear_shapes(&mut self)` | |
| `shape_count(&self) -> usize` | |
| `box_shape(&self, shape::Index) -> Result<&Cuboid, body::Error>` | `ShapeIndexOutOfRange` for a bad index. |
| `boxes(&self) -> &[Cuboid]` | |

Changing shapes marks the mass properties dirty. They are recomputed once, at
the start of the next step, so adding many shapes in one frame costs one
recompute.

## Pose

| Method | Default | Notes |
| --- | --- | --- |
| `set_transform(&mut self, &Transform)` | identity | The basis is re-orthonormalized through a quaternion. Wakes the body. |
| `set_position(&mut self, Vec3)` | origin | Moves the body origin, not the centre of mass. |
| `set_rotation(&mut self, Quat)` | identity | Normalized on the way in. |

Getters: `transform`, `position`, `rotation`. The quaternion is the source of
truth; `transform().basis` is derived from it after every step.

## Velocity

| Method | Notes |
| --- | --- |
| `set_linear_velocity(&mut self, Vec3)` | m/s of the centre of mass. Wakes the body. |
| `set_angular_velocity(&mut self, Vec3)` | rad/s about the centre of mass. Wakes the body. |
| `velocity_at_position(&self, world_position: Vec3) -> Vec3` | `v + ω × (p − centre of mass)`. |

Getters: `linear_velocity`, `angular_velocity`.

## Mass

| Method | Notes |
| --- | --- |
| `set_mass(&mut self, kilograms: f32) -> Result<(), body::Error>` | Overrides the derived total. The inertia tensor is scaled by the same ratio. `MassNotPositive` for a zero, negative or NaN value. |
| `reset_mass_properties(&mut self)` | Returns to the derived mass. |
| `mass(&self) -> f32`, `inverse_mass(&self) -> f32` | |
| `center_of_mass(&self) -> Vec3` | In body space. |
| `world_center_of_mass(&self) -> Vec3` | |
| `inertia(&self) -> &Basis` | Full 3x3 tensor about the centre of mass, in body space, kg·m². |
| `inverse_inertia_world(&self) -> &Basis` | `R I⁻¹ Rᵀ`, refreshed after every step. |

Derived mass is the sum over shapes of `density * 8 hx hy hz`. Each box
contributes `m/3 (hy² + hz²)` and the two cyclic terms on its own diagonal,
rotated by its shape basis and shifted to the body centre with the
parallel-axis theorem. A body whose shapes have no mass has mass 1, the
identity tensor and no collision.

The getters return the values from the last step. A body that has never been
stepped reports mass 1 until shapes have been added and the world has stepped.

## Gravity and damping

| Method | Default | Notes |
| --- | --- | --- |
| `set_gravity_scale(&mut self, f32)` | `1` | Multiplies the world gravity for this body; 0 floats. |
| `set_linear_damp(&mut self, f32)` | `0` | Per second. Applied as `v *= 1 / (1 + h c)` every substep. Negative values clamp to 0. |
| `set_angular_damp(&mut self, f32)` | `0` | As above for angular velocity. |

Getters: `gravity_scale`, `linear_damp`, `angular_damp`.

## Forces and impulses

| Method | Notes |
| --- | --- |
| `apply_central_impulse(&mut self, Vec3)` | N·s, changes velocity immediately. |
| `apply_impulse(&mut self, impulse: Vec3, world_position: Vec3)` | Also changes angular velocity about the centre of mass. |
| `apply_torque_impulse(&mut self, Vec3)` | N·m·s. |
| `apply_central_force(&mut self, Vec3)` | N, accumulated until the next step and then cleared. |
| `apply_force(&mut self, force: Vec3, world_position: Vec3)` | Also accumulates torque. |
| `apply_torque(&mut self, Vec3)` | N·m, cleared after the next step. |
| `set_constant_force(&mut self, Vec3)`, `constant_force(&self) -> Vec3` | Persists until changed. |
| `set_constant_torque(&mut self, Vec3)`, `constant_torque(&self) -> Vec3` | Persists until changed. |

Positions are **world** positions. Every call except the constant ones wakes
the body.

## Inspection

| Method | Notes |
| --- | --- |
| `island(&self) -> u32` | Which island the body was in after the last step. Bodies sharing a value are connected through touching contacts; static bodies never join an island. The value is an internal index, stable only within a step, so compare it, do not store it. |
| `sleep_velocity(&self) -> f32` | The measure the sleep test compares against `Settings::sleep_velocity_threshold`: linear speed plus angular speed times the body's reach, or its drift across the step, whichever is larger. Zero while asleep. |

Both are written by the world during a step.

## Sleeping

| Method | Default | Notes |
| --- | --- | --- |
| `set_can_sleep(&mut self, bool)` | `true` | `false` keeps the body and its whole island awake. |
| `set_bullet(&mut self, bool)`, `bullet(&self) -> bool` | `false` | A bullet that moves fast is swept against dynamic bodies as well as static shapes after the solve, so it cannot tunnel through a thin moving body. Other bodies are swept against static shapes only. Costs a second pass for the bullets that move fast. |
| `set_debris(&mut self, bool)`, `debris(&self) -> bool` | `false` | A debris body collides with static and kinematic bodies only: it forms no contact with any other rigid body, debris or not, and no bullet is swept against it, so a cloud of small pieces costs contacts against the world alone. Ray casts and queries still see it. A change drops the body's contacts and wakes it. The scene sets it on pieces that destruction made, when they are at most 7 cells along each axis and 50 solid cells. |
| `set_sleeping(&mut self, bool)` | `false` | `true` stops the body and zeroes its velocity; `false` wakes it. |

`sleeping()` reports the current state. A body sleeps when everything it
touches has been still for `Settings::time_to_sleep`; see
[Physics world](physics-world.md). A sleeping body is skipped by the solver
and costs almost nothing. It wakes when an awake body touches it, when a
static body it rests on moves, when a setter above changes it, or when a body
it touched is destroyed.

## Simulation

| Method | Default | Notes |
| --- | --- | --- |
| `set_simulated(&mut self, bool)` | `true` | `false` takes the body out of the step entirely. |

A body that is not simulated has no broad-phase proxies, so it forms no
contacts and is never hit by a ray cast. It is not
integrated, not solved, and not counted by `awake_bodies` or `sleeping_bodies`
but by `inactive_bodies` instead, and its sleep timer does not advance. Nothing
about it is discarded: transform, velocities, mass properties, shapes, island
and sleep state all survive, so `set_simulated(true)` resumes it exactly where
it stopped. Clearing the flag drops the body's existing contacts and therefore
wakes whatever was resting on it.

[`Scene`](../scene/scene.md) owns this flag for a body it created: it clears
and restores it from the owning entity's `active_in_hierarchy` state, so a game
using entities toggles [activation](../scene/entity.md) rather than this
setter.

## Voxel grid

| Method | Notes |
| --- | --- |
| `set_voxel_grid(&mut self, Handle)` | After every step [`Scene::step_physics`](../scene/scene.md) writes the body pose to the owning entity, which carries the grid with it. A body with no entity writes the pose to this grid's transform directly. |
| `voxel_grid(&self) -> Handle` | Invalid handle when none is attached. |

The grid origin follows the body origin, so voxel `(x, y, z)` sits at
`transform * (v * 0.1)`. Add a `Cuboid` whose `transform.origin` is the
grid's half size so the collider covers the same volume; the centre of mass
then lands in the middle of the block. Destroying the grid clears the
attachment.

## Example

```rust
let handle = scene.create_rigid_body()?;
let crate_body = scene.rigid_body_mut(handle).expect("body was just created");
let half = Vec3::new(0.15, 0.15, 0.15);
let mut shape = Cuboid::default();
shape.half_extents = half;
shape.transform.origin = half;
shape.material.density = 600.0;
crate_body.add_box(&shape);
crate_body.set_position(Vec3::new(0.3, 1.0, 0.3));
crate_body.set_rotation(Quat::from_axis_angle(
    Vec3::new(0.0, 0.0, 1.0),
    8.0_f32.to_radians(),
));
crate_body.set_voxel_grid(grid_handle);
```

See also: [Box shape](box-shape.md), [Physics material](physics-material.md),
[Static body](static-body.md), [Physics world](physics-world.md),
[Physics](../../physics.md).
