# Physics

The physics layer simulates rigid bodies made of boxes. It is the foundation
for voxel destruction: a broken-off piece of a voxel grid becomes a rigid body
whose collider is the set of boxes its voxels decompose into. Voxel-vs-voxel
contacts, splitting, joints and kinematic bodies do not exist yet.

Everything a game touches is in the public API:
[Rigid body](api/physics/rigid-body.md), [Static body](api/physics/static-body.md),
[Box shape](api/physics/box-shape.md), [Physics material](api/physics/physics-material.md)
and [Physics world](api/physics/physics-world.md). This page describes what
happens inside a step.

## Implementation

The simulation is the Rust crate `voxel_physics` in `crates/`, linked into
the engine through the `voxel_native` static library like the other Rust
crates; the worker pool it steps on is the crate `voxel_tasks`. Rust owns the
bodies, the broadphase, the contacts, the constraint graph, the islands, the
solver and every spatial query. It never owns a voxel grid and knows nothing of
destruction: reading impacts and applying a fracture to bodies stays in
`Scene`, while the stress, the failure of voxels and the splitting of a grid are
the Rust crate `voxel_grid`.

`cpp/engine/physics` is the thin C++ facade over it and keeps the public API of
`PhysicsWorld`, `RigidBody`, `StaticBody` and the query types exactly as games
and the editor use them. A world is named by a nonzero token and the C ABI in
`cpp/engine/physics/physics_bridge.hpp` mirrors the calls in
`crates/voxel_native/src/ffi/physics.rs`. C++ owns every allocation; no
Rust type, panic or pointer to Rust memory crosses it. A failure comes back as
a status that the facade turns into the exception the C++ engine always threw:
`std::out_of_range` for a handle that is not live or a shape index outside the
body, `std::invalid_argument` for a mass that is not positive.

**Bodies are mirrors.** `RigidBody` and `StaticBody` hold the world token, their
handle and a copy of everything their getters return: the shapes, the pose, the
velocities, the mass properties, the flags, the island and the sleep velocity.
Every setter calls into Rust and replaces the copy with the state the call
returns, so a getter sees a setter at once. The solver, the continuous phase,
sleeping and waking change bodies the caller never touched, so the Rust world
records every body whose state may differ from what C++ last read: bodies the
solver moved, bodies that fell asleep or woke, bodies whose logged edits were
applied (which refreshes their mass), and bodies a wake of their island
reached. After `step()`, after a query, and after a destroy, the facade takes
that list and refreshes the mirror of each body on it, and the derived
velocities of kinematic static bodies. Between those points a body changes only
through its own setters. Mass, inertia and the island are therefore refreshed
lazily, as they always were: a new shape changes `mass()` at the next step or
query, not at once.

The facade keeps each mirror at a fixed address until the body is destroyed, so
a `RigidBody&` or `StaticBody&` stays valid while other bodies are created and
destroyed, and moving a `PhysicsWorld` keeps every reference valid. `RigidBody`
and `StaticBody` can no longer be copied or constructed by a game; they only
exist inside a world. The impact samples that destruction reads are copied into
the facade after each step and exposed to `Scene` through the internal
`PhysicsWorldInternal::impacts`.

Debug controls and the voxel grid a body is attached to are facade state, not
Rust state; the world does not read `PhysicsDebug`, `Scene` does.

## Where collider materials come from

A voxel body does not carry a `PhysicsMaterial` of its own. When its colliders
are rebuilt, the grid is greedily decomposed into boxes of one material id
each, and every box takes its `PhysicsMaterial` from that id's palette entry:
density, friction, restitution and rolling resistance are copied across and
clamped non-negative. The palette entry starts from the id's band, so a voxel
painted into the wood band weighs 600 kg/m³ without anyone configuring it. The
bands are listed in [the material reference](api/voxel/material.md).

Ids in the `Unphysical` band are skipped entirely, exactly as empty cells are,
so they render without producing a collider. `strength`, `emissive`,
`roughness` and `metallic` never reach the physics layer.

## Fixed step

The engine loop accumulates frame time and runs `Scene::step_physics` once
per `fixed_step_seconds` owed, at most `max_steps_per_frame` times per frame;
time beyond the cap is dropped so a stall does not turn into a spiral. Steps
run before `App::update`, and `FrameInfo::physics_steps` says how many ran.
The scene records every rigid body's pose before and after each step, and the
frame loop blends the pair with the accumulator's leftover fraction before it
builds the render frame, so the renderer draws a smooth path between stepped
poses rather than the last stepped transform. The blend is a render pose only:
it never reaches a body, a collider, an entity transform or a ray cast, so
nothing in this page's description of a step depends on it. It is on by default,
`Scene::set_transform_interpolation` turns it off. [Entity](api/scene/entity.md) has the contract.

That blend covers rigid bodies and nothing else. A character controller or any
other state a game advances itself in `App::fixed_update` changes only at the
fixed rate, so reading it directly in `App::update` makes it step once per
physics step while the display runs faster. On a camera that is the whole
screen jumping together, which reads as jitter rather than as a slow object.
`FrameInfo::physics_alpha` is how far the frame sits between the last step and
the next: keep the previous value alongside the current one and blend the pair
by it before handing anything to a camera. Interpolate every quantity that
moves the view, not just position; a height that changes at the fixed rate
steps just as visibly.

A body whose `simulated` flag is clear is skipped by every stage of the step:
it gets no broadphase proxies, so it forms no contacts and no ray cast reaches
it, and it is neither integrated nor solved nor aged towards sleep. Its state
is untouched, so setting the flag again resumes it where it stopped. `Scene`
drives the flag from the owning entity's `active_in_hierarchy` state; see
[Entity](api/scene/entity.md).

After each step the scene copies every simulated rigid body's transform onto
its owning entity, in ascending body handle order, and synchronizes the render
consumers in that entity's subtree: the attached voxel grid, and any grid,
light or camera on a descendant. Only a grid's transform version changes, so the
renderer re-uploads the 80-byte grid table and nothing else. Physics bodies on
descendants are not written, because the solver owns a body's transform.

## Solver

The solver uses Soft Step: a fixed number of substeps, each with one biased
solve and one unbiased relax pass, rather than many iterations of one step.

- **Mass properties** are recomputed lazily from the shapes: box inertia
  about the box centre, rotated by the shape basis, shifted to the body centre
  of mass with the parallel-axis theorem and summed. The inverse tensor is
  kept in body space and rotated into world space after every step.
- **Broadphase** keeps three dynamic AABB trees, one for static shapes, one
  for kinematic static shapes, which move, and one for rigid shapes. Each shape has a fat bounding box: its tight box grown by
  the speculative distance and then by a margin of an eighth of its extent,
  capped at 5 cm. A proxy is only re-inserted when its tight box escapes the
  fat one, and only moved proxies query for pairs. Static proxies query only
  the rigid tree, so static pairs never exist. Shapes owned by the same rigid
  body are filtered before creating contacts; compound bodies never collide
  with themselves.
- **Narrowphase** runs box-box SAT on 15 axes with the previous separating
  axis tested first. A face contact clips the incident face against the
  reference face and keeps points closer than the speculative distance, placed
  halfway between the surfaces. An edge contact is used when the best edge
  axis beats the best face axis by more than the linear slop. Manifolds are
  reduced to at most four points, and feature ids match points across steps so
  accumulated impulses carry over.
- **Narrowphase is skipped** for a pair whose relative pose has moved less
  than ten times the linear slop and rotated less than ten degrees since the
  manifold was built, with a conservative arc bound on the rotation. The cached
  manifold is reused with only its separations recomputed, which both saves the
  SAT and stops per-frame manifold noise from re-exciting a settled stack.
- **Constraint graph.** The graph is persistent, as in box3d. A contact takes
  a colour when it starts touching and gives it up when it stops touching or
  its island falls asleep. A contact between two dynamic bodies takes the
  lowest of the first 20 colours in which neither body already has a contact;
  a contact with a static or kinematic body claims only its dynamic body and
  takes the highest free colour from the top down, so those contacts are solved
  last and win over the ones before them. A contact that finds no free colour
  goes to an overflow list that is solved first and on one thread. Contacts of
  one colour share no body, so a colour can be solved in any order, in
  parallel, and four at a time. Colours are solved in ascending order. Solving
  in colour order converges a little slower than solving in contact order on
  tall stacks, which is the price of the parallelism.
- **Solver data** is copied out of the bodies at the start of the step into a
  contiguous array of 64-byte body states, and each constraint keeps the
  inverse masses and inverse inertia it needs, so the solve never touches a
  `RigidBody`. World inverse inertia is fixed for the step and refreshed when
  the poses are written back. Static and kinematic bodies are read-only entries
  in the same array, and are never written, so contacts against them do not
  conflict in a colour.
- **SIMD.** Each colour is packed into bundles of contacts stored one lane
  each. The warm start, both solves and restitution run on a whole bundle at
  once with the same arithmetic as the scalar overflow path, so a lane gives
  the same bits as solving that contact alone, whatever the width.
  `PhysicsSettings::simd_lanes` picks the width: zero chooses eight lanes with
  AVX2 and four otherwise, four and eight are honoured (eight only with AVX2),
  and one runs the scalar kernels for every colour, which gives the same bits
  and exists to check that. The width is chosen when a step starts, from a CPU
  check, and the eight-wide kernels are compiled for AVX2 on their own entry
  point so the rest of the engine still runs on any x86-64 CPU. The four-wide
  path uses SSE2 on x86-64 and plain arrays elsewhere. No path fuses a
  multiply with an add, so every width and every thread count produces the
  same results.
- **Threads.** Above 512 contacts, preparing constraints, packing bundles and
  the solver stages run on a spinning pool of `worker_threads` threads (zero
  picks the available parallelism, at most eight; one or fewer runs everything
  on the calling thread). The
  solver's whole substep loop is one job: the calling thread steps through the
  stages and the others claim blocks of bundles within each, so a colour costs
  one atomic per block and no wake-up. The broadphase bounds check, pair
  queries, pruning, the narrowphase, contact events and result storing run in
  parallel over blocks and are merged in block order.
- **Continuous collision.** After the solve, a body that moved more than half
  its smallest half extent in the step is swept from where it started to where
  it ended against every static shape along the way, with the conservative
  advancement used by `shape_cast`. If it would have passed through one, it is
  put back at the time of impact, and the speculative contact takes over on
  the next step. An ordinary body is swept against static shapes only. A
  body marked as a bullet is swept after all the others against dynamic bodies
  as well, using its motion relative to the other body from that body's pose at
  the start of the step, so a fast shot cannot pass through a thin moving
  plate. A body that already overlapped a shape at the start is left to the
  solver.
- **Contacts** are prepared once per step with anchors fixed relative to each
  centre of mass. Each substep recomputes the separation from the bodies'
  accumulated position and rotation deltas. Separated points get a hard bias
  that removes exactly the closing speed, penetrating points get a soft spring
  bias limited by the push-out speed. Friction is solved in the relax pass at
  a single separation-weighted anchor per manifold rather than per point, as a
  coupled two-axis tangent constraint plus a twist constraint about the normal
  bounded by a lever-arm-weighted budget, and an optional rolling resistance
  that drives relative angular velocity to zero. Four independent per-point
  friction constraints on a box face are over-constrained and fight each other,
  which is what keeps a stack rocking. Restitution is a separate pass after the
  substeps, applied only where the pre-solve approach speed exceeded the
  threshold and the point actually pushed.
- **Islands** are persistent, as in box3d. Every simulated rigid body starts in
  an island of its own. A contact that starts touching merges the islands of
  its two bodies, the smaller into the larger; a static or kinematic body has
  no island and does not connect any. A contact that stops touching only
  counts against its island. An island that has lost a contact is split lazily,
  by union-find over its own bodies, and only when it is the sleepiest island
  waiting to sleep; one island is split per step, after the narrowphase. A
  body's sleep velocity is its speed plus its angular speed times its extent,
  or its positional drift over the step, whichever is larger. Angular speed and
  rotation over the step are also checked against
  `sleep_angular_velocity_threshold`, independently of body size, so small
  voxel pieces cannot sleep while visibly rotating. An island sleeps when every
  member has been below both thresholds for `time_to_sleep` and none has
  `can_sleep` off, and a sleeping island wakes as a whole.
- **Solver sets.** Awake bodies, islands and contacts live in the awake set.
  When an island sleeps, its bodies, its touching contacts and its island move
  into a sleeping set of their own and its touching contacts leave the
  constraint graph; a non-touching contact with no awake body goes to a
  disabled list. Nothing in a sleeping set is visited by a step. A sleeping set
  wakes as a whole when a contact between one of its bodies and an awake body
  starts touching, when a contact of one of its bodies is destroyed, when a
  moving kinematic body has a contact with one of its bodies, or when the game
  wakes, moves, pushes or reshapes one of its bodies. The cost of a step is
  therefore in the awake bodies and contacts plus whatever changed, not in the
  size of the world. Bodies tell the world when they are changed: the world
  never scans them. The sleeping sets keep the `Persisted` contact events of
  their touching contacts, which are repeated every step without being
  recomputed.
- **Kinematic static bodies** are advanced before the broadphase: the pose
  their owner set becomes the current pose, and the difference over the step
  becomes a linear and a fake angular velocity, exactly as an animated body is
  handled. That velocity enters the contact as the surface velocity of an
  infinite-mass body, so the body carries and pushes rigid bodies but is never
  pushed back. Their proxies are moved rather than rebuilt, so contacts and
  accumulated impulses survive, and rigid bodies touching a moving kinematic
  body are woken before narrowphase.

Contacts against static bodies are solved after contacts between two rigid
bodies, so the ground gets the last word.

After collision detection has finished waking bodies, each step builds compact
active-body and active-contact lists addressed by index. Substeps reuse those
lists. Warm starting retains contact order; separate index lists retain
dynamic-first, static-last solving order. The lists are valid only during the
step, when body, contact and delta storage cannot change. Biased and relaxation
passes are compiled separately, and rolling friction matrix inversion is
skipped when rolling resistance is zero.

Destruction builds reusable, index-addressed owner lookup tables once per
impact-processing step, validates handle generations, and indexes damage
buffers directly. It skips this preparation when no impact meets the speed
threshold. Damage application still runs in voxel-body handle order.

Profiler zones distinguish collider synchronization, destruction, the step,
pair updates, narrowphase, contact preparation, solving, continuous collision
and contact events. The Rust world reports its phases through a hook the facade
installs, so they appear in `.vprof` captures exactly as before, including the
`physics worker N` streams and their `worker job` zones; the frame profiler is
the only receiver, and the phase zones do not appear in Tracy builds.

The step is deterministic, and its results do not depend on the thread count or
the SIMD width: every loop runs in handle order, no hash map order leaks into
results, and work that runs in parallel is either independent per item or
merged back in index order. `PhysicsSettings::worker_threads` sets the count.
Every float expression keeps the operand order and association of the C++
implementation the Rust crate was ported from and never fuses a multiply with
an add, so a step gives the same bits as that implementation did.

## Destruction

Destruction runs after the solver, inside `Scene::step_physics`, and reads the
impacts the step recorded. The pass is `voxel_scene::bodies` in Rust, which
keeps the table of voxel bodies and asks the scene to create, replace and
destroy their grids, physics bodies and entities. An impact below `minimum_impact_speed` is ignored.
Every other impact spreads stress over the voxels within
`maximum_damage_radius` of its contact point, falling off with
`stress_falloff_radius`, and a voxel fails when the stress it has taken this
step reaches its material's `strength`.

What the failures leave behind is decided by connectivity, never per voxel:

- The voxels that survive are flood filled into connected components. The
  largest component that is still anchored keeps the original body; on a static
  body an anchored component stays static, and every other component becomes a
  dynamic body of its own. `anchor_below` names the last grid row that counts
  as anchored.
- The voxels that failed are flood filled the same way, so what breaks out is
  the chunk they form, not one body per voxel. A wall built with weak mortar
  between strong bricks therefore sheds bricks, because the joints fail first
  and the bricks are what is left connected.
- Debris off a static body leaves along the accumulated impulse, but never
  faster than the closing speed of the impact that freed it. Without that cap a
  small failed mass divides a large impulse and the piece leaves at hundreds of
  metres a second.
- A body spends its first `destruction_settle_steps` steps unable to take part
  in destruction, as either side of an impact. Pieces are created exactly where
  they broke off, still touching what they came from, and without the settle
  window their first contacts feed straight back into the stress field: one hit
  then removes a third of a wall in a chain reaction instead of punching a hole
  in it.

The stress field, the flood fills and the pieces are computed by the Rust crate
`voxel_grid` behind `cpp/engine/voxel/grid_bridge.hpp`. `Scene` turns each impact
into a call that adds its stress to the grid's `GridDamage`, asks `GridFracture`
what failed and which components held, and then creates the bodies, entities
and handles for the pieces it takes from the fracture.

`DestructionStats` reports the impacts, failed voxels and bodies created by
the last step, and the editor's Physics tab reads it.

## Ray queries

`PhysicsWorld::ray_cast` is the public immediate-query boundary. It first
synchronizes changed shapes and transforms, then asks the broadphase for the
closest box intersecting the finite input segment. The query does not advance
time, create contacts or wake bodies. Bodies that are not simulated have no
proxies, so they are invisible to it.

The broadphase traverses its dynamic and static AABB trees without allocating.
It rejects nodes with a segment-versus-AABB slab test, visits the nearer child
first and shortens the active segment after every closer narrowphase hit. The
narrowphase transforms the segment into each oriented box's local space and
uses the same slab intervals to recover the entry fraction and face normal.
Equal fractions are resolved in packed body and shape handle order rather than
tree traversal order.

The public result keeps rigid and static handles distinct. This lets a game
apply an impulse only to a rigid result while using either kind for selection,
surface placement or effects. See [Ray cast](api/physics/ray-cast.md).

## Conventions

Units are kilograms, metres, seconds, newtons, newton-seconds for impulses and
radians per second for angular velocity. Rotations are unit quaternions;
`Transform::basis` is derived from the quaternion. Positions passed to
`apply_impulse` and `apply_force` are world positions. Contact normals point
from the first shape to the second.

## Verifying

`cargo test --workspace` at the repository root runs the crate's own tests.
The headless tests in `cpp/engine/tests/test_physics_world.cpp` drop a cube onto
a floor and check it rests within the linear slop, hold a five-cube stack for
five seconds, bounce a cube with restitution 1 back above 90 % of its drop
height, hold and slide a cube on a 20° slope at friction 0.6 and 0.1, and
check that islands sleep together and wake when something lands on them.

See also: [Architecture](architecture.md), [Rendering](rendering.md).
