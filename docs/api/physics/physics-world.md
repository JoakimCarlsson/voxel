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
and its storage is a pimpl. The simulation itself runs in the Rust crate
`voxel_physics`; this class is the C++ facade over it, described in
[Physics](../../physics.md#implementation).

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

A `RigidBody&` or `StaticBody&` the world returns is a mirror of state held by
the simulation. It stays valid until that body is destroyed, however many other
bodies are created or destroyed meanwhile, and it survives moving the
`PhysicsWorld`. The mirror of a body is refreshed by its own setters and, for
every body a step, a query or a destroy changed, when that call returns, so a
getter never reads stale state between calls. Bodies cannot be copied, moved
or constructed outside a world.

## Queries

| Method | Notes |
| --- | --- |
| `std::optional<RayCastHit> ray_cast(const RayCastQuery&)` | Synchronizes changed shapes and transforms, then returns the closest box hit. |
| `std::optional<ShapeCastHit> shape_cast(const ShapeCastQuery&)` | Sweeps a box along a translation and returns the first box it touches. |
| `std::size_t shape_overlap(const ShapeOverlapQuery&, std::span<ShapeOverlapContact> out)` | Writes the penetrating contacts of a box held in place and returns how many. |

Ray casting is an immediate, side-effect-free query over the current body
state. It is non-const because synchronizing the internal broadphase updates
its acceleration structures, and because applying the changes the game made
since the last step can refresh the mass, island and sleep state of bodies. See [Ray cast](ray-cast.md) for the request,
result and initial-overlap contracts, and [Shape cast](shape-cast.md) for the
box sweep and overlap queries.

## Contact events

`std::span<const PhysicsContactEvent> contact_events() const noexcept` returns
the contacts that changed or persisted during the last `step`. Each event
carries its `ContactPhase` (`Began`, `Persisted` or `Ended`), the rigid and
static body handles of both shapes, and the first manifold point's position,
normal, impulse and closing speed. The span is rebuilt by every step, so copy
what outlives it. [`SceneRuntime`](../scene/scene-runtime.md) maps these to
entities and delivers them as [`ContactEvent`](../scene/engine-events.md).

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

A step runs, in order: changes the game made to bodies since the last step
(wakes, moves, reshapes, `simulated` toggles), static body and kinematic
updates, broadphase update and pair finding, the box-box narrowphase over awake
contacts with the resulting touch and untouch changes applied to islands and the
constraint graph, one pending island split, then `substeps` rounds of velocity
integration, warm starting, a biased solve, position integration and an unbiased
relax pass, then restitution, then continuous collision against static shapes,
then sleeping. Applied forces are cleared at the end. The results do not depend
on `worker_threads`. A step visits awake bodies and awake contacts and whatever
changed; islands that are asleep cost nothing. A body's own setters tell the
world about a change, so change bodies only through the `RigidBody` the world
gave you.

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
| `float sleep_angular_velocity_threshold` | `0.05` | rad/s, independent of body size. Both final angular speed and rotation over the step must be below this limit before the sleep timer advances. |
| `float time_to_sleep` | `0.5` | s of stillness before an island sleeps. |
| `bool sleeping_enabled` | `true` | |
| `bool contact_recycling_enabled` | `true` | Skip the narrowphase for pairs that have barely moved and reuse the manifold, updating only the separation. |
| `bool continuous_enabled` | `true` | Sweep bodies that moved more than half their smallest half extent against static shapes after the solve, and put them back at the time of impact so they cannot tunnel. |
| `std::uint32_t simd_lanes` | `0` | Solver vector width. `0` picks the widest the CPU supports, `4` forces the four-wide path, `8` asks for the eight-wide one, which falls back to four where AVX2 is missing, and `1` runs the scalar kernels. Every width gives the same results, so this only changes speed. Like `worker_threads` it is not stored in scene files. |
| `std::uint32_t worker_threads` | `0` | Threads the step may use, counting the calling thread. `0` picks the hardware thread count, at most 8. `1` runs everything on the calling thread. Steps with few contacts stay on the calling thread. |

| Method | Notes |
| --- | --- |
| `void set_settings(const PhysicsSettings&)` | Read at the start of the next step. |
| `const PhysicsSettings& settings() const` | |
| `void set_gravity(Vec3)`, `Vec3 gravity() const` | Shortcut for the field above. |

## `PhysicsDebug`

The run controls, reached with `debug()` and mutated in place the way
`Scene::environment()` is.

| Method | Notes |
| --- | --- |
| `PhysicsDebug& debug() noexcept` | Const overload available. |

| Field | Default | Meaning |
| --- | --- | --- |
| `paused` | `false` | Read by the frame loop, not by `step()`. |
| `single_steps` | `0` | Steps the frame loop should run while paused, decremented as they run. |

`paused` and `single_steps` only affect the engine's frame loop. Calling
`step()` directly always steps, which is what the headless tests rely on.

## `PhysicsStats`

| Field | Meaning |
| --- | --- |
| `awake_bodies`, `sleeping_bodies` | Simulated rigid bodies by state at the start of the step. |
| `inactive_bodies` | Rigid bodies whose `simulated` flag is clear, which the step skips entirely. |
| `static_bodies` | Simulated static bodies. |
| `broad_phase_pairs` | Shape pairs whose fat bounds overlap. |
| `touching_contacts` | Pairs with at least one contact point. |
| `contact_points` | Sum of points over touching pairs, at most 4 each. |
| `islands` | Islands of rigid bodies, awake and asleep, as of the end of the step. An island that lost a contact is counted as one until it is split. |
| `recycled_contacts` | Pairs that reused their manifold instead of running the narrowphase. |
| `solver_lanes` | Vector width the solver used this step, `4` or `8`. |
| `contact_colors` | Colours the solver used this step, out of 23. Fewer colours mean fewer stages to synchronise. |
| `overflow_contacts` | Contacts that found no free colour and were solved serially first. |

## Example

```cpp
voxel::PhysicsSettings settings = scene.physics().settings();
settings.gravity = voxel::Vec3{0.0F, -3.7F, 0.0F};
settings.substeps = 6;
scene.physics().set_settings(settings);
```

See also: [Ray cast](ray-cast.md), [Shape cast](shape-cast.md), [Rigid body](rigid-body.md), [Static body](static-body.md),
[Scene](../scene/scene.md), [Physics](../../physics.md).
