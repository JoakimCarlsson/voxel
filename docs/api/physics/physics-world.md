# Physics world

```rust
use voxel_engine::physics::World;
use voxel_engine::physics::settings::Settings;
```

The simulation, in the crate `voxel_physics`. It owns every
[rigid body](rigid-body.md) and [static body](static-body.md), the broadphase,
the contacts between shapes and the solver settings, and advances all of it by
one fixed step at a time.

Exactly one exists per [Scene](../scene/scene.md), reached with
`scene.physics()` and `scene.physics_mut()`. The engine loop steps it through
`Scene::step_physics`; a game normally only reads `settings()` and `stats()`,
or adjusts gravity. `physics_mut` resolves pending entity transforms first, so
use it rather than holding a world of your own. See
[Physics](../../physics.md) for how the pieces fit.

## Bodies

Bodies are plain values owned by the world and addressed by the typed handles
`body::RigidHandle` and `body::StaticHandle`. A body reference stays valid
until the next call that takes the world mutably, so look a body up again
instead of storing the reference.

| Rigid | Static |
| --- | --- |
| `create_rigid_body() -> RigidHandle` | `create_static_body() -> StaticHandle` |
| `rigid_body(handle) -> &Rigid` | `static_body(handle) -> &Static` |
| `rigid_body_mut(handle) -> &mut Rigid` | `static_body_mut(handle) -> &mut Static` |
| `find_rigid_body(handle) -> Option<&Rigid>` | `find_static_body(handle) -> Option<&Static>` |
| `has_rigid_body(handle) -> bool` | `has_static_body(handle) -> bool` |
| `destroy_rigid_body(handle) -> Result<(), StaleHandle>` | `destroy_static_body(handle) -> Result<(), StaleHandle>` |
| `rigid_bodies() -> &[RigidHandle]` | `static_bodies() -> &[StaticHandle]` |

`rigid_body`, `rigid_body_mut`, `static_body` and `static_body_mut` panic on a
stale handle; use `find_*` or `has_*` when the handle may be stale. The slice
accessors are unordered; `ordered_rigid_bodies` and `ordered_static_bodies`
return handles sorted by slot. Destroying a body removes its contacts and wakes
whatever it touched.

A game that works through a `Scene` creates bodies with
`Scene::create_rigid_body` and `create_static_body`, which also make the owning
entity, and reads them back with `Scene::rigid_body` and `static_body`. Those
take the scene's `Handle`, not the typed ones.

## Joints

[Joints](joint.md) are owned by the world too: `create_joint`,
`destroy_joint`, `has_joint`, `joint`, `joints`, `set_joint_kind`,
`joint_angle` and `joint_reaction`. A joint dies with either of its bodies.

## Queries

| Method | Notes |
| --- | --- |
| `ray_cast(&mut self, &ray_cast::Query) -> Option<ray_cast::Hit>` | Synchronizes changed shapes and transforms, then returns the closest box hit. |
| `shape_cast(&mut self, &shape_cast::Query) -> Option<shape_cast::Hit>` | Sweeps a box along a translation and returns the first box it touches. |
| `shape_overlap(&mut self, &shape_cast::OverlapQuery, out: &mut [shape_cast::OverlapContact]) -> usize` | Writes the penetrating contacts of a box held in place and returns how many. |

Ray casting is an immediate, side-effect-free query over the current body
state. It takes `&mut self` because synchronizing the internal broadphase
updates its acceleration structures, and because applying the changes the game
made since the last step can refresh the mass, island and sleep state of
bodies. See [Ray cast](ray-cast.md) for the request, result and
initial-overlap contracts, and [Shape cast](shape-cast.md) for the box sweep
and overlap queries. `Scene` has the same three queries and returns the owning
entity with each hit.

## Contact events

`contact_events() -> &[contact::Event]` returns the contacts that changed or
persisted during the last `step`. Each event carries its `contact::Phase`
(`Began`, `Persisted` or `Ended`), the `rigid_a`, `static_a`, `rigid_b` and
`static_b` handles of both shapes, and the first manifold point's `point`,
`normal`, `impulse` and `closing_speed`. The slice is rebuilt by every step, so
copy what outlives it. `Scene::contact_events` maps these to entities and
delivers them as [`ContactEvent`](../scene/engine-events.md).

`impacts() -> &[contact::Impact]` lists one sample per touching manifold point
that carried an impulse, which voxel destruction reads.

## Stepping

| Method | Notes |
| --- | --- |
| `step(&mut self)` | Advances exactly `settings().fixed_step_seconds`. |
| `step_index(&self) -> u64` | Number of steps taken. |
| `stats(&self) -> &world::Stats` | Counts from the last step. |

The engine calls [`Scene::step_physics`](../scene/scene.md) from a fixed-step
accumulator, so `step()` is only called directly by a game that runs its own
schedule on a bare `World`. Calling `step()` directly does not copy body
transforms to entities or grids; `Scene::step_physics` does, and then runs
destruction.

A step runs, in order: changes the game made to bodies since the last step
(wakes, moves, reshapes, `simulated` toggles), static body and kinematic
updates, broadphase update and pair finding, the box-box narrowphase over awake
contacts with the resulting touch and untouch changes applied to islands and the
constraint graph, one pending island split, then `substeps` rounds of velocity
integration, warm starting, a biased solve, position integration and an unbiased
relax pass, then restitution, then continuous collision against static shapes,
then sleeping. Applied forces are cleared at the end. The results do not depend
on `worker_threads`. A step visits awake bodies and awake contacts and whatever
changed; islands that are asleep cost nothing.

`workers(&self) -> Workers<'_>` lends the worker threads of the step out
between steps. `Workers::each(count, job)` calls `job` once with every index
below `count`, on the workers and the calling thread at once and in any
order, and returns when every call has returned; a world without workers
runs them on the calling thread. It panics when called from inside one of its
own jobs. The scene builds the collision data of the pieces of a blast with
it.

## `Settings`

| Field | Default | Meaning |
| --- | --- | --- |
| `gravity: Vec3` | `(0, -9.81, 0)` | m/s². |
| `fixed_step_seconds: f32` | `1/60` | Length of one `step()`. Clamped to at least 10 µs. |
| `substeps: u32` | `4` | Solver substeps per step. At least 1. More substeps give stiffer, more accurate contacts for the same iteration count. |
| `max_steps_per_frame: u32` | `2` | Cap on steps the engine loop runs per rendered frame. Time beyond it is dropped, so a slow step slows the game down for a moment instead of piling more steps onto the next frames. At least 1. |
| `contact_hertz: f32` | `30` | Contact spring stiffness. Clamped internally to an eighth of the substep rate. Contacts with static bodies use twice this. |
| `contact_damping_ratio: f32` | `10` | Contact spring damping. Static contacts use half. |
| `contact_push_out_speed: f32` | `3` | m/s, the fastest overlapping bodies are separated. |
| `restitution_threshold: f32` | `1` | m/s, approach speed below which no bounce happens. |
| `linear_slop: f32` | `0.005` | m. The speculative contact distance is four times this. |
| `sleep_velocity_threshold: f32` | `0.05` | m/s, measured at the body's farthest point. |
| `sleep_angular_velocity_threshold: f32` | `0.05` | rad/s, independent of body size. Both final angular speed and rotation over the step must be below this limit before the sleep timer advances. |
| `time_to_sleep: f32` | `0.5` | s of stillness before an island sleeps. |
| `sleeping_enabled: bool` | `true` | |
| `contact_recycling_enabled: bool` | `true` | Skip the narrowphase for pairs that have barely moved and reuse the manifold, updating only the separation. |
| `continuous_enabled: bool` | `true` | Sweep bodies that moved more than half their smallest half extent against static shapes after the solve, and put them back at the time of impact so they cannot tunnel. |
| `simd_lanes: u32` | `0` | Solver vector width. `0` picks the widest the CPU supports, `4` forces the four-wide path, `8` asks for the eight-wide one, which falls back to four where AVX2 is missing, and `1` runs the scalar kernels. Every width gives the same results, so this only changes speed. Like `worker_threads` it is not stored in scene files. |
| `worker_threads: u32` | `0` | Threads the step may use, counting the calling thread. `0` picks every hardware thread up to 8, and beyond that seven in ten of them, at least 8 and at most 16. `1` runs everything on the calling thread. A step with fewer than 256 awake bodies stays on the calling thread unless the step before it took half a millisecond or more, as a handful of large voxel chunks falling makes it. |

| Method | Notes |
| --- | --- |
| `set_settings(&mut self, &Settings)` | Read at the start of the next step. |
| `settings(&self) -> &Settings` | |
| `set_gravity(&mut self, Vec3)`, `gravity(&self) -> Vec3` | Shortcut for the field above. |

## `world::Debug`

The run controls, reached with `debug()` and `debug_mut()`.

| Field | Default | Meaning |
| --- | --- | --- |
| `paused` | `false` | Read by the frame loop, not by `step()`. |
| `single_steps` | `0` | Steps the frame loop should run while paused, decremented as they run. |

`paused` and `single_steps` only affect the engine's frame loop. Calling
`step()` directly always steps.

## `world::Stats`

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
| `solver_lanes` | Vector width the solver used this step, `1`, `4` or `8`. Small independent islands retain this width within their jobs. |
| `contact_colors` | Colours the solver used this step, out of 23. Fewer colours mean fewer stages to synchronise. |
| `overflow_contacts` | Contacts that found no free colour and were solved serially first. |
| `longest_awake_seconds` | How long the body that has been awake longest has been awake, `f32`. A body counts from when it last woke. |
| `long_awake_bodies` | Awake bodies that have been awake for `world::LONG_AWAKE_SECONDS`, 10 seconds. A number that does not fall means bodies that never settle. |
| `moving_bodies` | Awake bodies above a sleep threshold this step, which keep their islands awake. The rest are only waiting out `time_to_sleep`. |
| `fastest_speed` | Speed of the fastest awake body in metres per second, `f32`. A body that fell out of the world shows here. |
| `largest_island` | Bodies in the largest awake island. |
| `bodies_that_cannot_sleep`, `islands_awaiting_split` | Awake bodies with `can_sleep` off, which hold their island awake, and awake islands that lost a contact and wait to be split. |
| `busiest_body_position`, `busiest_body_speed`, `busiest_body_cells` | Where the awake body with the largest sleep velocity is, that velocity in metres per second, and its solid cells. It is the body that holds its island awake, so it says where to look. |

All counters are `u32` except the two marked `f32`.

## Example

```rust
let mut settings = *scene.physics().settings();
settings.gravity = Vec3::new(0.0, -3.7, 0.0);
settings.substeps = 6;
scene.physics_mut().set_settings(&settings);
```

See also: [Ray cast](ray-cast.md), [Shape cast](shape-cast.md), [Rigid body](rigid-body.md), [Static body](static-body.md),
[Scene](../scene/scene.md), [Physics](../../physics.md).
