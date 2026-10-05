# Rigid body

```cpp
#include <voxel/rigid_body.hpp>
```

A dynamic body simulated by the [physics world](physics-world.md): it has
mass, falls under gravity, collides with other bodies and can be pushed around
with impulses and forces. Its collision volume is a set of
[box shapes](box-shape.md) in body space.

Bodies are created with [`Scene::create_rigid_body`](../scene/scene.md) and
addressed through `RigidBodyHandle`. A body with no shapes falls but collides
with nothing.

A `RigidBody` is the C++ mirror of a body in the simulation: every setter
writes through and every getter reads the mirror, which the world refreshes
after each step, query and destroy. A reference stays valid until the body is
destroyed. The class cannot be copied, moved or constructed by a game.

## Shapes

| Method | Notes |
| --- | --- |
| `ShapeIndex add_box(const BoxShape&)` | Returns the index of the new shape. Half extents below 1 mm are clamped up. Wakes the body. |
| `void remove_shape(ShapeIndex)` | Throws `std::out_of_range`. Later indices shift down by one. |
| `void clear_shapes() noexcept` | |
| `std::size_t shape_count() const noexcept` | |
| `const BoxShape& box(ShapeIndex) const` | Throws `std::out_of_range`. |
| `std::span<const BoxShape> boxes() const noexcept` | |

Changing shapes marks the mass properties dirty. They are recomputed once, at
the start of the next step, so adding many shapes in one frame costs one
recompute.

## Pose

| Method | Default | Notes |
| --- | --- | --- |
| `void set_transform(const Transform&)` | identity | The basis is re-orthonormalized through a quaternion. Wakes the body. |
| `void set_position(Vec3)` | origin | Moves the body origin, not the centre of mass. |
| `void set_rotation(Quat)` | identity | Normalized on the way in. |

Getters: `transform`, `position`, `rotation`. The quaternion is the source of
truth; `transform().basis` is derived from it after every step.

## Velocity

| Method | Notes |
| --- | --- |
| `void set_linear_velocity(Vec3)` | m/s of the centre of mass. Wakes the body. |
| `void set_angular_velocity(Vec3)` | rad/s about the centre of mass. Wakes the body. |
| `Vec3 velocity_at_position(Vec3 world_position) const` | `v + ω × (p − centre of mass)`. |

## Mass

| Method | Notes |
| --- | --- |
| `void set_mass(float kilograms)` | Overrides the derived total. The inertia tensor is scaled by the same ratio. Throws `std::invalid_argument` for a non-positive value. |
| `void reset_mass_properties() noexcept` | Returns to the derived mass. |
| `float mass() const`, `float inverse_mass() const` | |
| `Vec3 center_of_mass() const` | In body space. |
| `Vec3 world_center_of_mass() const` | |
| `const Basis& inertia() const` | Full 3x3 tensor about the centre of mass, in body space, kg·m². |
| `const Basis& inverse_inertia_world() const` | `R I⁻¹ Rᵀ`, refreshed after every step. |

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
| `void set_gravity_scale(float)` | `1` | Multiplies the world gravity for this body; 0 floats. |
| `void set_linear_damp(float)` | `0` | Per second. Applied as `v *= 1 / (1 + h c)` every substep. Negative values clamp to 0. |
| `void set_angular_damp(float)` | `0` | As above for angular velocity. |

## Forces and impulses

| Method | Notes |
| --- | --- |
| `void apply_central_impulse(Vec3)` | N·s, changes velocity immediately. |
| `void apply_impulse(Vec3 impulse, Vec3 world_position)` | Also changes angular velocity about the centre of mass. |
| `void apply_torque_impulse(Vec3)` | N·m·s. |
| `void apply_central_force(Vec3)` | N, accumulated until the next step and then cleared. |
| `void apply_force(Vec3 force, Vec3 world_position)` | Also accumulates torque. |
| `void apply_torque(Vec3)` | N·m, cleared after the next step. |
| `void set_constant_force(Vec3)`, `Vec3 constant_force() const` | Persists until changed. |
| `void set_constant_torque(Vec3)`, `Vec3 constant_torque() const` | Persists until changed. |

Positions are **world** positions. Every call wakes the body.

## Inspection

| Method | Notes |
| --- | --- |
| `std::uint32_t island() const noexcept` | Which island the body was in after the last step. Bodies sharing a value are connected through touching contacts; static bodies never join an island. The value is an internal index, stable only within a step, so compare it, do not store it. |
| `float sleep_velocity() const noexcept` | The measure the sleep test compares against `PhysicsSettings::sleep_velocity_threshold`: linear speed plus angular speed times the body's reach, or its drift across the step, whichever is larger. Zero while asleep. |

Both are written by the world during a step.

## Sleeping

| Method | Default | Notes |
| --- | --- | --- |
| `void set_can_sleep(bool)` | `true` | `false` keeps the body and its whole island awake. |
| `void set_bullet(bool)`, `bool bullet() const` | `false` | A bullet that moves fast is swept against dynamic bodies as well as static shapes after the solve, so it cannot tunnel through a thin moving body. Other bodies are swept against static shapes only. Costs a second pass for the bullets that move fast. |
| `void set_sleeping(bool)` | `false` | `true` stops the body and zeroes its velocity; `false` wakes it. |

`sleeping()` reports the current state. A body sleeps when everything it
touches has been still for `PhysicsSettings::time_to_sleep`; see
[Physics world](physics-world.md). A sleeping body is skipped by the solver
and costs almost nothing. It wakes when an awake body touches it, when a
static body it rests on moves, when a setter above changes it, or when a body
it touched is destroyed.

## Simulation

| Method | Default | Notes |
| --- | --- | --- |
| `void set_simulated(bool)` | `true` | `false` takes the body out of the step entirely. |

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
| `void set_voxel_grid(VoxelGridHandle)` | After every step [`Scene::step_physics`](../scene/scene.md) copies the body transform into this grid's transform. |
| `VoxelGridHandle voxel_grid() const` | Default handle when none is attached. |

The grid origin follows the body origin, so voxel `(x, y, z)` sits at
`transform * (v * 0.1)`. Add a `BoxShape` whose `transform.origin` is the
grid's half size so the collider covers the same volume; the centre of mass
then lands in the middle of the block. Destroying the grid clears the
attachment.

## Example

```cpp
const voxel::RigidBodyHandle handle = scene.create_rigid_body();
voxel::RigidBody& crate = scene.rigid_body(handle);
voxel::BoxShape shape{};
shape.half_extents = voxel::Vec3{0.15F, 0.15F, 0.15F};
shape.transform.origin = shape.half_extents;
shape.material.density = 600.0F;
crate.add_box(shape);
crate.set_position(voxel::Vec3{0.3F, 1.0F, 0.3F});
crate.set_rotation(voxel::quat_from_axis_angle(
    voxel::Vec3{0.0F, 0.0F, 1.0F}, voxel::radians(8.0F)));
crate.set_voxel_grid(grid_handle);
```

See also: [Box shape](box-shape.md), [Physics material](physics-material.md),
[Static body](static-body.md), [Physics world](physics-world.md),
[Physics](../../physics.md).
