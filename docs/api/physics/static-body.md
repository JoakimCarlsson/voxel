# Static body

```cpp
#include <voxel/static_body.hpp>
```

An immovable collider: floors, walls and anything else rigid bodies rest on.
It has a pose and a set of [box shapes](box-shape.md) but no mass, velocity or
forces.

Static bodies are created with
[`Scene::create_static_body`](../scene/scene.md) and addressed through
`StaticBodyHandle`. They never collide with each other, and the broadphase
never tests a static pair.

A `StaticBody` is the C++ mirror of a body in the simulation: every setter
writes through and every getter reads the mirror, which a step refreshes for
kinematic bodies, whose velocities it derives. A reference stays valid until
the body is destroyed. The class cannot be copied, moved or constructed by a
game.

## Shapes

| Method | Notes |
| --- | --- |
| `ShapeIndex add_box(const BoxShape&)` | Half extents below 1 mm are clamped up. `material.density` is ignored. |
| `void remove_shape(ShapeIndex)` | Throws `std::out_of_range`. |
| `void clear_shapes() noexcept` | |
| `std::size_t shape_count() const noexcept` | |
| `const BoxShape& box(ShapeIndex) const` | Throws `std::out_of_range`. |
| `std::span<const BoxShape> boxes() const noexcept` | |

## Pose

| Method | Default | Notes |
| --- | --- | --- |
| `void set_transform(const Transform&)` | identity | Re-orthonormalized through a quaternion. |
| `void set_position(Vec3)` | origin | |
| `void set_rotation(Quat)` | identity | |

Getters: `transform`, `position`, `rotation`.

Moving a static body or changing its shapes re-inserts it into the broadphase
at the next step, drops its contacts and wakes every rigid body that was
touching it. Static bodies are meant to move rarely; a body that moves every
frame is kinematic instead.

## Kinematic motion

| Method | Default | Notes |
| --- | --- | --- |
| `void set_kinematic(bool)` | `false` | The body is posed by its owner every step instead of teleported. |
| `Vec3 linear_velocity() const noexcept` | zero | Derived from the pose change over the last step. |
| `Vec3 angular_velocity() const noexcept` | zero | Derived from the rotation change over the last step. |
| `bool moving() const noexcept` | `false` | Either velocity is nonzero. |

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
| `void set_simulated(bool)` | `true` | `false` takes the body out of the step entirely. |

A body that is not simulated has no broad-phase proxies, so nothing collides
with it, no ray cast hits it, and `static_bodies` does
not count it. Its transform and shapes are kept, and clearing the flag drops
its contacts and wakes the rigid bodies that were resting on it, exactly as
moving it would. [`Scene`](../scene/scene.md) drives this flag from the owning
entity's `active_in_hierarchy` state.

## Example

```cpp
const voxel::StaticBodyHandle ground = scene.create_static_body();
voxel::BoxShape slab{};
slab.half_extents = voxel::Vec3{0.8F, 0.05F, 0.8F};
slab.transform.origin = voxel::Vec3{0.8F, 0.05F, 0.8F};
scene.static_body(ground).add_box(slab);
```

That collider matches a 16 x 1 x 16 voxel floor grid at the origin.

See also: [Rigid body](rigid-body.md), [Box shape](box-shape.md),
[Physics world](physics-world.md).
