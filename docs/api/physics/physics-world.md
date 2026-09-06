# Physics world

```cpp
#include <voxel/physics_world.hpp>
```

The simulation. It owns every [rigid body](rigid-body.md) and
[static body](static-body.md), the broadphase, the contacts between shapes
and the solver settings, and advances all of it by one fixed step at a time.

Exactly one exists per [Scene](../scene/scene.md), reached with
`scene.physics()`. The engine loop steps it; a game normally only reads
`settings()` and `stats()`, or adjusts gravity. `PhysicsWorld` is move-only
and its storage is a pimpl.

## Bodies

| Rigid | Static |
| --- | --- |
| `create_rigid_body()` | `create_static_body()` |
| `rigid_body(handle)` | `static_body(handle)` |
| `has_rigid_body(handle)` | `has_static_body(handle)` |
| `destroy_rigid_body(handle)` | `destroy_static_body(handle)` |
| `rigid_bodies()` | `static_bodies()` |

These behave like the scene's other object methods: accessors throw
`std::out_of_range` on a stale handle, `has_*` is `noexcept`, and the span
accessors are unordered. `Scene` forwards to them so a game can create bodies
next to its grids and lights. Destroying a body removes its contacts and
wakes whatever it touched.

## Stepping

| Method | Notes |
| --- | --- |
| `void step()` | Advances exactly `settings().fixed_step_seconds`. |
| `std::uint64_t step_index() const noexcept` | Number of steps taken. |
| `const PhysicsStats& stats() const noexcept` | Counts from the last step. |

The engine calls [`Scene::step_physics`](../scene/scene.md) from a fixed-step
accumulator, so `step()` is only called directly by tests or by a game that
runs its own schedule. Calling `step()` directly does not copy body
transforms to attached voxel grids; `Scene::step_physics` does.

A step runs, in order: mass property refresh, broadphase update and pair
finding, contact pruning, box-box narrowphase, contact preparation, then
`substeps` rounds of velocity integration, warm starting, a biased solve,
position integration and an unbiased relax pass, then restitution, then
island building and sleeping. Applied forces are cleared at the end.

## `PhysicsSettings`

| Field | Default | Meaning |
| --- | --- | --- |
| `Vec3 gravity` | `{0, -9.81, 0}` | m/s². |
| `float fixed_step_seconds` | `1/60` | Length of one `step()`. Clamped to at least 10 µs. |
| `std::uint32_t substeps` | `4` | Solver substeps per step. At least 1. More substeps give stiffer, more accurate contacts for the same iteration count. |
| `std::uint32_t max_steps_per_frame` | `4` | Cap on steps the engine loop runs per rendered frame. Time beyond it is dropped. At least 1. |
| `float contact_hertz` | `30` | Contact spring stiffness. Clamped internally to an eighth of the substep rate. Contacts with static bodies use twice this. |
| `float contact_damping_ratio` | `10` | Contact spring damping. Static contacts use half. |
| `float contact_push_out_speed` | `3` | m/s, the fastest overlapping bodies are separated. |
| `float restitution_threshold` | `1` | m/s, approach speed below which no bounce happens. |
| `float linear_slop` | `0.005` | m. The speculative contact distance is four times this. |
| `float sleep_velocity_threshold` | `0.05` | m/s, measured at the body's farthest point. |
| `float time_to_sleep` | `0.5` | s of stillness before an island sleeps. |
| `bool sleeping_enabled` | `true` | |

| Method | Notes |
| --- | --- |
| `void set_settings(const PhysicsSettings&)` | Read at the start of the next step. |
| `const PhysicsSettings& settings() const` | |
| `void set_gravity(Vec3)`, `Vec3 gravity() const` | Shortcut for the field above. |

## `PhysicsStats`

| Field | Meaning |
| --- | --- |
| `awake_bodies`, `sleeping_bodies` | Rigid bodies by state at the start of the step. |
| `static_bodies` | |
| `broad_phase_pairs` | Shape pairs whose fat bounds overlap. |
| `touching_contacts` | Pairs with at least one contact point. |
| `contact_points` | Sum of points over touching pairs, at most 4 each. |
| `islands` | Connected groups of rigid bodies. |

The statistics overlay shows the step count, awake and sleeping bodies and
touching contacts.

## Example

```cpp
voxel::PhysicsSettings settings = scene.physics().settings();
settings.gravity = voxel::Vec3{0.0F, -3.7F, 0.0F};
settings.substeps = 6;
scene.physics().set_settings(settings);
```

See also: [Rigid body](rigid-body.md), [Static body](static-body.md),
[Scene](../scene/scene.md), [Physics](../../physics.md).
