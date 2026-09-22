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
`Scene::set_transform_interpolation` turns it off, and the debug panel's
Physics tab has a checkbox for it. [Entity](api/scene/entity.md) has the contract.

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
- **Broadphase** keeps two dynamic AABB trees, one for static shapes and one
  for rigid shapes. Each shape has a fat bounding box: its tight box grown by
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
- **Islands** are rebuilt every step by union-find over touching rigid pairs;
  static bodies do not connect islands. A body's sleep velocity is its speed
  plus its angular speed times its extent, or its positional drift over the
  step, whichever is larger. Angular speed and rotation over the step are also
  checked against `sleep_angular_velocity_threshold`, independently of body
  size, so small voxel pieces cannot sleep while visibly rotating. An island
  sleeps when every member has been below both thresholds for `time_to_sleep`
  and none has `can_sleep` off, and
  wakes as a whole otherwise.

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
active-body and active-contact lists with resolved body and delta pointers.
Substeps reuse those lists. Warm starting retains contact order; separate index
lists retain dynamic-first, static-last solving order. These pointers are valid
only during the step, when body, contact and delta storage cannot change.
Biased and relaxation passes are compiled separately, and rolling friction
matrix inversion is skipped when rolling resistance is zero.

Destruction builds reusable, index-addressed owner lookup tables once per
impact-processing step, validates handle generations, and indexes damage
buffers directly. It skips this preparation when no impact meets the speed
threshold. Damage application still runs in voxel-body handle order.

Tracy zones distinguish collider synchronization, destruction, broadphase,
narrowphase, contact preparation, warm starting, solving and island sleeping.
`make benchmark` measures the entire headless scene step; see
[Getting started](getting-started.md) for its scenarios and output.

The step is single-threaded and deterministic: every loop runs in handle
order and no hash map order leaks into results.

A 55-crate pyramid settles and sleeps in about 60 steps, one second of
simulated time. `engine/tests/test_scene_debug.cpp` locks that in.

## Destruction

Destruction runs after the solver, inside `Scene::step_physics`, and reads the
impacts the step recorded. An impact below `minimum_impact_speed` is ignored.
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

## Debug views

`PhysicsDebug` on the world holds a flag per view;
`build_physics_debug_lines` walks the world into
a `DebugLines` buffer of coloured line vertices; `build_render_frame` copies
that into `RenderFrame::debug_vertices`; and `DebugPassVulkan` draws it as a
line list after the composite, inside the swapchain pass. The lines depth-test
against the voxel depth written by the primary pass, so a wireframe behind a
wall is hidden by it, and they do not write depth.

The walk draws colliders, broadphase bounds, island bounds, contact points and
normals, centres of mass, and a four-bucket sleep heat readout. State colours
use this priority: static first, then sleeping, then awake, with island hues
replacing the awake colour in `Island` mode. Nothing is culled and sleeping
bodies are drawn like any other, because the point is to see what is asleep.

Crates spawned from the panel are ordinary voxel bodies, so they are part of
the scene rather than debug ghosts. The renderer's 64-grid limit bounds how
many can be drawn, not how many can be simulated: past the limit a crate keeps
colliding and sleeping but is no longer rendered. Lifting that limit is the
next piece of renderer work.

Spawned crates use zero rolling resistance, including the material inherited
by their broken pieces. Nonzero rolling resistance applies an angular brake
at contacts and can hold small pieces on an edge even with sleeping disabled.
Ordinary contact friction remains enabled so boxes can grip the floor while
tipping onto a face.

## Conventions

Units are kilograms, metres, seconds, newtons, newton-seconds for impulses and
radians per second for angular velocity. Rotations are unit quaternions;
`Transform::basis` is derived from the quaternion. Positions passed to
`apply_impulse` and `apply_force` are world positions. Contact normals point
from the first shape to the second.

## Verifying

The headless tests in `engine/tests/test_physics_world.cpp` drop a cube onto
a floor and check it rests within the linear slop, hold a five-cube stack for
five seconds, bounce a cube with restitution 1 back above 90 % of its drop
height, hold and slide a cube on a 20° slope at friction 0.6 and 0.1, and
check that islands sleep together and wake when something lands on them.
`make run` shows a 12.8 m demo floor with one static block per material band.
F3 opens the debug panel. The demo's Game tab has spawn buttons that drop
voxel crates of the material chosen in its picker; with the Physics tab's
collider wireframes on they should tumble, settle without jitter, turn from
green to grey as they sleep, and the awake count should fall to zero. Crates
of a weak band break on impacts that leave a hard-metal crate intact, which
the destruction counters on the Physics tab report.

See also: [Architecture](architecture.md), [Conventions](conventions.md),
[Rendering](rendering.md).
