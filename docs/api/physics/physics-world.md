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

## Queries

| Method | Notes |
| --- | --- |
| `std::optional<RayCastHit> ray_cast(const RayCastQuery&)` | Synchronizes changed shapes and transforms, then returns the closest box hit. |

Ray casting is an immediate, side-effect-free query over the current body
state. It is non-const because synchronizing the internal broadphase updates
its acceleration structures. See [Ray cast](ray-cast.md) for the request,
result and initial-overlap contracts.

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
| `float sleep_angular_velocity_threshold` | `0.05` | rad/s, independent of body size. Both final angular speed and rotation over the step must be below this limit before the sleep timer advances. |
| `float time_to_sleep` | `0.5` | s of stillness before an island sleeps. |
| `bool sleeping_enabled` | `true` | |
| `bool contact_recycling_enabled` | `true` | Skip the narrowphase for pairs that have barely moved and reuse the manifold, updating only the separation. |

| Method | Notes |
| --- | --- |
| `void set_settings(const PhysicsSettings&)` | Read at the start of the next step. |
| `const PhysicsSettings& settings() const` | |
| `void set_gravity(Vec3)`, `Vec3 gravity() const` | Shortcut for the field above. |

## `PhysicsDebug`

The debug view and run controls, reached with `debug()` and mutated in place
the way `Scene::environment()` is. Everything the built-in physics tab
toggles lives here, so a game can drive the same views itself.

| Method | Notes |
| --- | --- |
| `PhysicsDebug& debug() noexcept` | Const overload available. |

| Field | Default | Meaning |
| --- | --- | --- |
| `draw_colliders` | `false` | One wireframe box per shape, coloured by `color_mode`. |
| `draw_bounds` | `false` | Each shape's broadphase fat bounds in gold, the box that actually drives pair finding. |
| `draw_island_bounds` | `false` | One box per island in orange red, the union of its members' bounds. |
| `draw_contacts` | `false` | A cross per manifold point: lime and larger when new this step, light blue when touching, blue when speculative, dark blue when beyond the speculative distance. |
| `draw_contact_normals` | `false` | A short segment along each manifold normal. Needs `draw_contacts`. |
| `draw_centers_of_mass` | `false` | A red, green and blue axis triad at each body's centre of mass. |
| `draw_sleep` | `false` | A cross at the centre of mass, coloured blue through sky blue and orange to red as `sleep_velocity` rises past the threshold. This is the view that answers why something will not sleep. |
| `color_mode` | `State` | `State` colours static dark grey, awake green and sleeping grey. `Island` gives each island its own hue, keeping sleeping and static bodies on their state colours. |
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
| `islands` | Connected groups of rigid bodies. |
| `recycled_contacts` | Pairs that reused their manifold instead of running the narrowphase. |

The debug panel's Stats tab shows the step count, awake, sleeping and inactive
bodies, and touching contacts.

## Example

```cpp
voxel::PhysicsSettings settings = scene.physics().settings();
settings.gravity = voxel::Vec3{0.0F, -3.7F, 0.0F};
settings.substeps = 6;
scene.physics().set_settings(settings);
```

## The physics tab

Builds with Dear ImGui enabled draw a debug panel, on by default and toggled
with F3. Its Physics tab shows the counts above, a checkbox for every
`PhysicsDebug` flag, pause and single step, sliders over `PhysicsSettings`,
the destruction settings and their counters, a list of the scene's entity
groups with their member and active counts, and a table of every body with its
island, whether it is simulated, its sleep state and its sleep velocity.

Spawning test bodies is the game's job, not the engine's: `spawn_debug_crates`
and `spawn_debug_crate_pyramid` in `<voxel/scene_debug.hpp>` build them, and an
app drives them from its own tab through `App::debug_ui`. The demo's Game tab
spawns a crate, a column or a pyramid of the chosen material, and clears what
it spawned.

Spawned crates are real voxel bodies: each gets its own voxel grid sized from
the half extent slider, a matching box collider and a colour of its own, so it
renders and simulates like anything else in the scene. The renderer draws at
most 64 grids, so past that a spawned crate still simulates but stops being
drawn; the panel shows the grid count against the limit and warns when it is
crossed.

See also: [Ray cast](ray-cast.md), [Rigid body](rigid-body.md), [Static body](static-body.md),
[Scene](../scene/scene.md), [Physics](../../physics.md).
