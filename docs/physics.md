# Physics

The physics layer simulates rigid bodies made of boxes and of voxel grids, and
the joints between them. It is the foundation for voxel destruction: a
broken-off piece of a voxel grid becomes a rigid body whose collider is its
grid.

Everything a game touches is in the public API:
[Rigid body](api/physics/rigid-body.md), [Static body](api/physics/static-body.md),
[Box shape](api/physics/box-shape.md), [Physics material](api/physics/physics-material.md),
[Joint](api/physics/joint.md) and [Physics world](api/physics/physics-world.md).
This page describes what happens inside a step.

## Implementation

The simulation is the crate `voxel_physics`; the worker pool it steps on is the
crate `voxel_tasks`. `voxel_physics::World` owns the bodies, the broadphase,
the contacts, the constraint graph, the islands, the solver and every spatial
query. It never owns a voxel grid and knows nothing of destruction: reading
impacts and applying a fracture to bodies is done by the scene
(`voxel_stage::Stage`, exported by `voxel_engine` as `Scene`), while the stress,
the failure of voxels and the splitting of a grid are the crate `voxel_grid`.

The scene owns exactly one world, reached with `scene.physics()` and
`scene.physics_mut()`. Bodies live inside the world and are addressed by
`body::RigidHandle` and `body::StaticHandle`. `World::rigid_body` and
`World::static_body` panic on a handle that is not live; `find_rigid_body` and
`find_static_body` return `Option`, and `destroy_rigid_body` and
`destroy_static_body` return `Result<(), StaleHandle>`. `Rigid::set_mass`
returns `Err(body::Error::MassNotPositive)` for a mass that is not positive,
and the shape setters return `Err(body::Error::ShapeIndexOutOfRange)` for an
index outside the body.

A setter changes the body at once. The solver, the continuous phase, sleeping
and waking change bodies the caller never touched, so the world records every
body whose state may differ from what a caller last read, and the scene takes
that list after a step to copy poses to entities. Mass, inertia and the island
are refreshed lazily: a new shape changes `mass()` at the next step or query,
not at once.

The impact samples that destruction reads are recorded by each step and read
with `World::impacts`. Debug controls are `World::debug` and `debug_mut`; the
world does not read them, the scene does.

## Where collider materials come from

A voxel body does not carry a `PhysicsMaterial` of its own. When its collider
is rebuilt, the grid becomes one voxel shape, and every cell takes its
`PhysicsMaterial` from its id's palette entry: density, friction, restitution
and rolling resistance are copied across and clamped non-negative. A contact
mixes the materials of the two cells at its deepest point. The palette entry starts from the id's band, so a voxel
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

After each step the scene copies the transform of every simulated rigid body
the step changed onto its owning entity, in ascending body handle order, and
synchronizes the render consumers in that entity's subtree: the attached voxel
grid, and any grid, light or camera on a descendant. The bodies come from
`World::take_changed_bodies`, so a body that sleeps costs nothing here, in the
interpolation that follows or in the check for bodies that fell out of the
world: a scene of ten thousand bodies at rest steps in the time of the few that
move. Only a grid's transform version changes, so the renderer re-uploads the
records of the grid table that changed and nothing else. Physics bodies on
descendants are not written, because the solver owns a body's transform.

## Solver

The solver uses Soft Step: a fixed number of substeps, each with one biased
solve and one unbiased relax pass, rather than many iterations of one step.

- **Mass properties** are recomputed lazily from the shapes: box inertia
  about the box centre, rotated by the shape basis, shifted to the body centre
  of mass with the parallel-axis theorem and summed. The inverse tensor is
  kept in body space and rotated into world space after every step.
- **Broadphase** keeps four dynamic AABB trees, one for static shapes, one
  for kinematic static shapes, which move, and separate trees for ordinary
  rigid shapes and debris. Debris queries only the static and kinematic
  trees, ordinary rigid shapes skip the debris tree, and static shapes query
  both rigid trees, so debris collides with the world alone. Each shape has a fat
  bounding box: its tight box grown by the speculative distance and swept
  along the distance the body is expected to travel in the coming step, its
  velocity with the step's gravity times the step, then grown by a margin of
  an eighth of its extent, capped at 5 cm, and stretched three more steps of
  travel ahead, at most half its diagonal, so a fast body re-inserts its
  proxy once every few steps and not every step. A debris shape pairs with
  the static shapes alone, of which a larger box meets few more, so its box
  is grown by a quarter of its diagonal and stretched eight steps ahead, at
  most three diagonals: a crumb in flight or tumbling in place moves its
  proxy a few times a second. A proxy is only re-inserted when its tight box
  escapes the fat one, and only moved proxies query for pairs. Static proxies
  query only the rigid trees, so static pairs never exist. Shapes owned by
  the same rigid body are filtered before creating contacts; compound bodies
  never collide with themselves.
- **Narrowphase** runs box-box SAT on 15 axes with the previous separating
  axis tested first. A face contact clips the incident face against the
  reference face and keeps points closer than the speculative distance, placed
  halfway between the surfaces. An edge contact is used when the best edge
  axis beats the best face axis by more than the linear slop. Manifolds are
  reduced to at most four points, and feature ids match points across steps so
  accumulated impulses carry over.
- **Voxel shapes.** A voxel body is one shape: a `shape::Cuboid` whose box is
  the extent of the grid and whose `voxels` hold `voxels::VoxelCollision`, one
  byte per cell with a solid bit and six open-face bits, set where the
  neighbouring cell is empty or outside the grid. Mass, centre of mass and
  inertia are summed over the solid cells, each a solid cube of its own density.
  The box is the broadphase proxy, so a hollow body has a loose bound, and a
  rebuilt collider costs one pass over the grid rather than a decomposition:
  rows are sorted into empty, full and mixed, and a full row between four
  full rows is open only at its two ends, so the inside of a solid body is
  marked a row at a time. That pass runs in the step after a grid changed, on
  the thread that steps. When the grid knows which cells were written since
  the collider was built (`Grid::cells_changed_since`), as it does after an
  impact chipped it, the collider is patched in place instead with
  `VoxelCollision::patch`: the scene takes the collision data from the body,
  redoes the cells of the changed boxes and the open faces of the rows around
  them and gives it back, so nothing of the size of the grid is read, copied
  or allocated and the data is what the whole pass gives. A static or
  kinematic voxel body is patched where it is, with `Static::patch_voxels`:
  its shape, proxy and contacts stay, the manifolds of the contacts near the
  changed cells are rebuilt and only the bodies near them are woken, so a
  building chipped at one end leaves a pile asleep at the other. The rigid
  shapes near the changed cells are found in the broadphase and their
  contacts with the body looked up by pair, so chipping a building that
  thousands of pieces lie on costs the few beside the chip. The collision
  data also keeps one bit for every block of four cells cubed, set while a
  cell of the block has an open face and kept up to date by a patch; a scan
  asks it first and reads no row of a stretch that holds no surface. A dynamic
  body's shape is replaced, since its mass changes with it, and its contacts
  are made again. A body created from a
  [`VoxelBodyBlueprint`](api/voxel/voxel-body-blueprint.md) skips it: the
  blueprint ran the same pass when it was built, on whichever thread the game
  chose, and the body gets the finished shape at creation. The shape is a
  function of the grid alone, so the simulation is the same either way.
- **Voxel narrowphase** first asks whether the two bounding boxes are apart:
  a pair that holds no points and whose boxes are apart along the axis that
  parted them last step is left as it is, at the cost of one projection, so the
  many pairs whose fat boxes overlap while the bodies do not touch cost almost
  nothing. Otherwise it visits only the cells with an open face inside the
  overlap of the two bounding boxes. Of two voxel shapes it walks the grid of
  more cells and looks the cells of the other up around each: the few rows of
  a building that a piece of rubble lies within are read in a stretch, while
  walking the rubble would look into the building around every cell of it.
  Cached surface bounds for each x row
  skip empty rows and clip the scan to surface cells, and each row is clipped
  again to the stretch that can reach the other box. Each pair of cells is tested as two cubes
  by a separating axis test that gives one point halfway between them, or the
  four corners of the patch they share when they meet face to face. The axes
  and projected radii of voxel cubes are prepared once per shape pair and
  reused for each cell pair, preserving the separating-axis arithmetic. A contact
  whose axis of least penetration points through a closed face is retried along
  the open faces alone, which keeps the corner of a tilted cell sinking into a
  flat face, and drops the contacts of cells side by side. Impulses of a
  manifold pass to the new points with the same feature id, or the nearest point
  within 5 cm. A contact whose normal points through a face that touches another
  solid cell is bent along the open faces when little of it is lost, so a body
  does not catch on the seams of a flat surface. The points found are grouped by normal, two normals belonging to
  one group when their dot product exceeds 0.95. Each group keeps at most
  64 candidates as they are found; a group that finds more keeps only its
  outermost points from then on, the farthest along eight directions in its
  plane and the deepest, so a patch of thousands of cells is followed a point
  at a time in constant space. The final reduction
  keeps at most four points. Candidate buffers are reused across pairs and
  steps by each narrowphase thread, and rebuilt manifolds are stored inline. A pair keeps at most four groups, the deepest first. A
  pair that involves a voxel shape therefore has up to four contacts: the one
  the broadphase created and up to three siblings it owns (`Contact::parent`
  and `siblings`), which share its proxies and live and die with it. A group
  goes to the contact whose last normal it agrees with, by a dot product above
  0.9, so a contact keeps its accumulated impulses while its normal holds, and
  a contact left without a group stops touching. Threads claim contacts sixteen
  at a time, so a few costly pairs do not hold one thread back, and hand the
  groups to the contacts of their pair themselves; only a pair that needs a
  sibling contact that does not exist yet is finished after the parallel
  narrowphase, in contact order. A voxel pair whose fat boxes overlap by more
  than 4096 cells of its finer grid, such as a large piece of a building on
  the ground, is set aside by the thread that meets it and scanned after the
  others, largest first: the largest few, one for every four threads, one at
  a time with the scan of each spread over the threads, and the rest handed
  out one to a thread.
  Of two voxel shapes, the scan walks the grid of more cells,
  unless one has more than 65536 cells and the stretches of surface rows the
  other has within its box are at least four times fewer: a falling tower
  beside a building walks the building's few rows there, not its own
  hundreds of thousands of cells. A scan of 2048 rows of cells or more is split
  into parts of 256 rows whichever thread runs it; each part groups its points in
  a buffer of its own, which keeps as few points as any group does, and the
  points the parts kept are grouped again in row order, so the result does
  not depend on whether the parts ran on one thread or many.
  A contact is updated from its own state alone and the changes are sorted
  by contact,
  so the result does not depend on the thread count. A manifold is reused only
  while the primary contact can be, and the siblings follow it. When two cells
  sink into each other by more than half a cell, the closed faces stop
  mattering and the pair is parted along the shallowest axis of the two
  bounding boxes instead, since each side's shell would otherwise push the other
  way and bodies that overlap that far would never separate. A rigid body sunk
  that deep into a static one is parted the other way along that axis when the
  shallowest way would push it on in the direction it moved, so a thin body
  driven past the middle of a thin floor goes back up and not through. Before
  any cell is looked at, a test of the two bounding boxes answers whether a
  shape can sink into another at all, which makes the many poses a sweep tries
  away from its target cheap. A scan that walks 4096 cells or more of a grid
  against another asks, for each block of four cells cubed, whether a surface
  cell of the other grid lies within reach of it, once, from that grid's
  surface map, and passes a block that has none: a large piece of which a
  corner is near a building is walked at that corner.
- **Solid grids.** A grid whose cells are all solid with one material knows
  it (`VoxelCollision::solid_box_material`) until a cell of it is written,
  and collides as its box: two such grids meet as two boxes, one manifold of
  up to four points, and against any other grid the scan walks the cells of
  the other grid against the box alone, the axes of a cell and the box
  worked out once for the scan. When the pair looks ahead, two solid grids
  still walk the cells of one against the box of the other, whose many
  points hold a fast thin slab that turns as it strikes better than the one
  face or edge two boxes meet at.
- **Looking ahead.** A voxel pair whose relative travel in the coming step,
  plus how far a corner of either body can swing by its spin, is more than
  half its finer cell, and more than the speculative distance, would
  otherwise sink into or pass through the other between two steps. A pair
  that touched last step is scanned where it is. A pair of two rigid bodies
  that did not touch is first tested with its bounding boxes swept along the
  travel, then with its boxes on the axis that parted them last and their six
  face axes, each less the part of the travel along it; one that stays apart
  keeps no points. Any other is swept, as the continuous phase sweeps, trying
  the end of the travel too,
  to where its shapes first come within the linear slop of each other, and
  scanned with the first shape moved there and its points moved back as
  speculative points, half the distance moved, their separation grown by the
  part of it along their normal. When the travel left closes along a normal
  the pair had or the scan found by at least half a cell, the pair is scanned
  once more, keeping points that far beyond the speculative distance, up to
  six cells; the cells of the other shape are then looked up along the path
  of each cell, so the scan costs in proportion to the travel and not its
  cube. Manifolds whose nearest point the travel and the swing cannot close
  are dropped, so a body sliding past another keeps only what lies ahead of
  it, and a kept manifold keeps all its points, so the far side of a slab
  that strikes at an edge and turns stays held. The solver lets the
  speculative points stop the approach exactly, so two thin slabs thrown at
  each other meet instead of passing through. A rigid body that has yet to
  reach a static one is left to the continuous phase.
- **Voxel queries.** A ray walks the cells of a voxel shape and hits the first
  solid cell it enters. A swept box is tested against the cells its bounds
  overlap and a contact is kept only when it leaves through an open face. An
  overlap test returns the points of each group. Continuous collision sweeps a
  voxel shape that travelled fast by trying it at steps that move no point of
  it more than half a cell, along its travel and its turn, and stopping it
  before the first pose that sinks a quarter of a cell into a static shape; a
  shape that already sinks in at the start, as one that struck and turned
  can, is stopped where it would sink in deeper by the same margin, so that
  it cannot go on through.
- **Debris** is a flag of a rigid body. A debris shape pairs
  with static and kinematic shapes only, never with another rigid body, and a
  bullet's sweep skips debris. The scene flags a body that
  destruction made as debris when its grid is at most 7 cells along every axis
  and holds at most 50 solid cells, and refreshes the flag each time it rebuilds
  the colliders; a body a game created is never debris. An impact of a debris
  body causes no damage, to the debris or to what it strikes, so the rubble
  of a blast does not stress the building it rains on. A hole does not carve
  a piece destruction made that is no larger than debris, and a pass turns
  only the 64 strongest impacts, by impulse, into damage. A grid of four
  million cells or more, such as a whole building, finds what came loose
  around the failed cells alone and never searches the whole grid: the
  groups that reach out of the boxes around the damage are taken to stay
  joined.
- **Narrowphase is skipped** for a pair whose relative pose has moved less
  than ten times the linear slop and rotated less than ten degrees since the
  manifold was built, with a conservative arc bound on the rotation, and whose
  travel does not need looking ahead along the normals it had. The cached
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
  `Settings::simd_lanes` picks the width: zero chooses eight lanes with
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
  picks the available parallelism, read once per process, at most eight; one
  or fewer runs everything on the calling thread). A step with fewer than 256
  awake bodies runs every phase on the calling thread, since waking the
  workers costs more than its work. The
  solver's whole substep loop is one job: the calling thread steps through the
  stages and the others claim blocks of bundles within each, so a colour costs
  one atomic per block and no wake-up. For SIMD solves on the worker pool with
  at least 512 contacts,
  at least three occupied colours, at least eight independent islands and no
  island over 128 contacts, islands are instead assigned to jobs by descending cost, each to the least-loaded
  job. A job owns all the bodies of its islands, packs its colours at the
  requested SIMD width and runs complete substeps without global barriers.
  Overflow remains first and colours retain their order within every island.
  The partition is independent of thread count. Larger connected islands use
  the global colour stages. The world tells the solver how many contacts its
  largest awake island holds, and a solve with an island too large to batch
  is not searched for small ones. The broadphase bounds check, pair
  queries, pruning, the narrowphase, the expected motion of the bodies, the
  copy of the awake bodies into the solver and of the solved poses back, the
  list of the solver's contacts, contact events, the sleep timers and result
  storing run in parallel over blocks and are merged in block order.
- **Continuous collision.** After the solve, a body any point of which moved
  more than half its smallest half extent in the step, by its travel or its
  turn, is swept from where it started to where it ended against every static
  shape along the way. A voxel shape is tried at poses along both its travel
  and its turn, slerped along the shorter arc, at steps that move no point of
  it more than half a cell, so a fast spinning slab or rod cannot cut through
  a thin wall or floor between two steps; a plain box is cast along its
  travel. If it would have passed through one, it is put back along its
  travel and its turn to the time of impact, and the speculative contact takes
  over on the next step. A voxel shape whose path, its turn included, holds no
  solid cell of a voxel target is passed without trying a pose, so a sweep
  through the empty rooms of a building costs a box test. The poses are first
  tried at the shallowest depth that counts, which is all a sweep that meets
  nothing costs; only one that sinks in somewhere looks at how deep the shape
  started. The bodies that
  moved fast are picked out first, in large blocks, and swept in small ones,
  so a step in which nothing moved fast pays for the test alone. They are
  swept heaviest first, by the solid cells of their voxel shapes: the sweep
  of a wall takes hundreds of times as long as that of a crumb, and so the
  threads each start on a heavy one and none is left to finish one alone
  after the rest are done. What the sweeps find is applied in body order
  whatever order they ran in. An ordinary
  body is swept against static shapes only. A debris body is not posed
  along its path: there are thousands of crumbs after a blast, a few cells
  across each, and all one has to be kept from is going through a wall. A
  ray is cast from the middle of each of its boxes along the travel, as far
  as the travel and the reach of the box along it, and the crumb stops
  where the leading face of its box has touched what the ray enters; one
  whose leading face is already against a shape goes half the way that is
  left to its middle, so it neither goes through nor hangs. A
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
  threshold and the point actually pushed. A contact between two dynamic
  bodies sees the lighter at most four times lighter than the other: a crumb
  under a falling wall, many times lighter, cannot push back within the
  solver's iterations and the wall would crush through it.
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
  `can_sleep` off, and a sleeping island wakes as a whole. Both thresholds
  grow with the island, by a fifth for each body beyond two up to three times,
  because a pile of a thousand bodies always has a few that move a little and
  would otherwise keep every other body awake. A body's rest timer restarts
  only when it moves above twice its thresholds; between the thresholds and
  that it holds, so a body that jitters around a threshold still sleeps. A body
  below that limit has its velocities multiplied by 0.98 each step, which takes
  the energy out of the small cycles it can fall into on its contacts; once it
  has been awake for a second that holds up to a metre per second. A body
  that has been awake for three seconds and still moves less than half a metre
  per second counts as at rest, so something that keeps pushing a body a
  little cannot keep a pile of thousands awake for good.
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
- **Joints** are the revolute and the weld joint of box3d: a hinge keeps a
  point of two bodies together with one three by three solve and their axes
  together with a two by two solve of the parts of the relative rotation
  across the axis, and solves its spring, motor and limits about the axis
  one after the other; a weld solves the relative rotation with the inverse
  of the summed inverse inertias, then the point. A joint is prepared once
  a step from the poses of its bodies, with frames kept relative to the
  body origin so that a voxel body whose centre of mass moved under damage
  keeps its hinge where it was. It is a soft constraint of 60 Hz and a
  damping ratio of 2, lowered to a quarter of the substep rate. In every
  substep the joints are warm started, solved with bias and, after the
  positions are integrated, solved again without it, each time before the
  contacts of the same stage. They run as one block in the order of their
  slots, so one thread solves them whatever the thread count, and a solve
  with joints does not take the path of independent small islands. An
  island holds no list of its joints: two rigid bodies that share a joint
  are merged into one island when the joint is made or either body is
  activated, the split of an island joins its bodies over their joints as
  well as over its contacts, and removing a joint counts like a removed
  contact, so both bodies sleep and wake together. A joint that does not
  let its bodies collide drops the contacts between them when it is made,
  and the pair search skips the pair while it lives; when the joint goes
  the proxies of both bodies are queued as moved so the pair is found
  again. A joint dies with either body.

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

A capture shows the `voxel colliders` and `voxel destruction` zones inside
`physics step`. The world's own phases (pair updates, narrowphase, contact
preparation, solving, continuous collision and contact events) are reported to
a `voxel_tasks::Hook` installed with `World::set_hook`, with the ids in
`voxel_physics::profile`; the stock engine installs none, so they do not appear
in captures unless a host installs one.

The step is deterministic, and its results do not depend on the thread count or
the SIMD width: every loop runs in handle order, no hash map order leaks into
results, and work that runs in parallel is either independent per item or
merged back in index order. `Settings::worker_threads` sets the count.
Every float expression keeps a fixed operand order and association and never
fuses a multiply with an add, so a step gives the same bits on every run.

## Destruction

Destruction runs after the solver, inside `Scene::step_physics`, and reads the
impacts the step recorded, the blows struck with `Scene::strike_voxels` and the
holes carved with `Scene::make_hole`. The pass is `voxel_scene::bodies`, which
keeps the table of voxel bodies and asks the scene to create, replace and
destroy their grids, physics bodies and entities. An impact below `minimum_impact_speed` is ignored.
Every other impact spreads stress over the voxels within
`maximum_damage_radius` of its contact point, falling off with
`stress_falloff_radius`, and a voxel fails when the stress it has taken this
step reaches its material's `strength`.

An impact also crushes. A collision loses energy, half the impulse of the
contact times its closing speed, and that energy is spent breaking up both
bodies from where they touched. Only the 64 strongest impacts of a step are
turned into damage, but each stands for all the energy its two bodies lost
at every point they touched, so the whole weight of a landing counts however
many points share it. An impact of a debris body counts as well when it
stops 100 kg or more: the crumb is caught under something heavy. A voxel
takes two fifths of its material's `strength` times its volume, so a voxel
of plaster takes 80 J and one of concrete 480 J, and the two bodies share
the energy by how easily the material each is struck in gives way, one over
its strength: concrete that lands on wood mostly destroys the wood, and a
material of infinite strength, or the ground, takes nothing and leaves it
all to the other body. A static body pays like any other.

The two bodies are crushed differently, by the boxes of their grids:

- The smaller one, or the only one when the other is the ground, is crushed
  from the contact from voxel to touching voxel, nearest first by a distance
  that counts four times as much along the way the bodies closed as across
  it. It loses a layer off the face that struck, never across a gap, until
  the energy is spent, a voxel it cannot pay for is in the way, or the
  ragged distance from the contact reaches 6 m. A slow topple loses a thin
  layer and a long fall metres; what lies behind the crush stays whole,
  comes loose by connectivity as below, and is crushed again on its own
  next impact.
- The larger one is crushed only where the smaller is in its way: the voxels
  that the box of the smaller, rounded to the ball that fits it and grown by
  0.25 m with a ragged edge, would sweep along the way the bodies closed,
  and no deeper than 0.6 m. A boulder thrown at a wall therefore breaks a
  ragged hole of its own size and not a ball as large as its energy.

When everything a crush could reach has gone and energy is left, that energy
has passed: nine tenths of that share of the impulse of the contact is taken
back from the two bodies when the fracture is applied, never more than the
same share of their closing speed. What broke through a floor carries on
with the speed it has left and strikes what lies beneath, so a heavy chunk
has its weight behind it, a boulder goes on through wall after wall until
its energy is gone, and the storeys above a floor that is taken out come
down into the storeys below instead of resting on them.

The rubble a struck body sheds is thrown out sideways from where it was
struck, across the direction of the blow, at three tenths of the closing
speed and at most 7 m/s, so what is left of the body has room to drive on
into where the rubble was.

The crushed voxels come away as debris, cracked into rubble like the debris
of any other break. Only the dust of the cracks vanishes, and the voxels
within 0.2 m of the edge of a hole that a body breaks through, so the rubble
does not wedge in the hole it came out of. A body at rest closes slower than
`minimum_impact_speed` and is not crushed, and neither are two bodies whose
contacts stop less than 300 kg between them, impulse over closing speed:
rubble lands without being ground down further. There is no switch for it
beside `enabled`.

A hole does not go by stress. It removes every voxel within a radius of its
middle that depends on the hardness class of the voxel's material band: the
soft radius for the softest class, the medium radius for brick, concrete and
weak metal, the hard radius for hard metal, and none for heavy metal, rock
and the unbreakable. An explosion is one hole whose three radii shrink, so it
takes plaster and wood far out, masonry nearer and steel only at its heart.

Both break a ragged ball out of a grid. The distance of a voxel from the
middle is warped by a fixed function of its direction, up to about a quarter
either way in broad lobes, and by a few centimetres from one voxel to the
next, so the edge is rough and the same hit always leaves the same edge.
Not every failed voxel becomes debris:

- The failed voxels within 0.185 m of the edge of what failed are pulverised.
  For a hole that is the band inside each of its three radii; for stress it
  is the voxels that would have held had the impact been that much further
  away. They leave the grid, are reported as breaks for the game to show as
  dust, and become no body. A hit that fails less than that depth only chips
  voxels away and creates nothing to simulate, and debris does not sit flush
  against the wall it came from.
- The rest is cracked: up to eight planes of random direction, two for each
  metre from the middle of the debris to its furthest face, pass near its
  middle, and the voxels within 5 cm of a plane are pulverised as well. The
  planes follow from the cells that failed, so a step is still
  deterministic.

What the failures leave behind is decided by connectivity, never per voxel:

- The voxels that survive are flood filled into connected components. The
  largest component that is still anchored keeps the original body; on a static
  body an anchored component stays static, and every other component becomes a
  dynamic body of its own. `anchor_below` names the last grid row that counts
  as anchored. `anchor_sides` also anchors a component that reaches one of the
  four vertical faces of the grid, for terrain made of static bodies side by
  side: each body is analysed alone, so ground that is undercut in one body
  but continues into the next is held only by this flag. No connectivity is
  followed across bodies. A piece that becomes a body of its own never has it.
- The debris is flood filled the same way, so what breaks out is the chunks
  the cracks leave, not one body per voxel and not one lump the shape of the
  hole. A wall built with weak mortar between strong bricks therefore sheds
  bricks, because the joints fail first and the bricks are what is left
  connected.
- A group of fewer than 5 voxels that would leave its body, debris or not,
  is pulverised instead of becoming a body: a crumb costs the solver and the
  renderer as much as a chunk and is not seen. Its voxels are reported as
  breaks like the rest of the dust. Once a scene holds more than 500 dynamic
  voxel bodies that least size grows with the fourth power of their number,
  up to 4000 voxels, debris is no longer cracked into rubble, and debris
  that would come away as a piece below the least size does not fail at
  all: it stays where it is, so nothing of it is lost. A collapse so makes
  hundreds of chunks and not tens of thousands of crumbs.
- A contact between two bodies neither of which a game made, pieces and
  what is left of what they broke off, does no damage unless its points stop
  1000 kg between them. Rubble that knocks against rubble is not ground to
  dust.
- Debris off a static body leaves along the accumulated impulse, but never
  faster than the closing speed of the impact that freed it. Without that cap a
  small failed mass divides a large impulse and the piece leaves at hundreds of
  metres a second. A hole applies no impulse, so what it cuts out keeps the
  motion of the body it came from and, off a static body, starts at rest.
- A dynamic piece lighter than 1000 kg is set spinning at 0.5 rad/s about an
  axis that follows from the step and its handle, so what breaks does not move
  as one rigid shape. Dynamic voxel bodies start with an angular damping of
  0.24 a second, which leaves 0.996 of a body's spin after a step, so the
  debris tumbles to rest.
- A body spends its first 8 steps settling. A body a game created takes part
  in no impact meanwhile. A piece takes none of the body it broke off or of
  the pieces that broke off with it: pieces are created exactly where they
  broke off, still touching what they came from, and without the settle
  window their first contacts feed straight back into the stress field, so
  one hit removes a third of a wall in a chain reaction instead of punching
  a hole in it. Against everything else a piece counts at once, so a chunk
  that lands within those steps is crushed like any other.

The stress field, the flood fills and the pieces are computed by the crate
`voxel_grid`. The scene turns each impact into a call that adds its stress to
the grid's `Damage`, asks `Fracture::analyze` what failed and which components
held, and then creates the bodies, entities and handles for the pieces.

The scene does not wait for a fracture. A pass notes the stress and the
holes of its step and hands every damaged grid to a thread of the scene's
own (`voxel_stage::analysis`, the thread `voxel fracture`), as a picture of
the grid that shares its voxels until one of the two is written, and goes
on. The thread carves the holes and works the fractures out, a building
with its own work spread over up to six threads and small grids side by
side, while the frames go on. The pass three steps later collects what it
found and applies it: what a step breaks comes away three steps, a
twentieth of a second, after it. The step that applies a fracture follows
from the step the damage was done in and never from how long the thread
took, so a run is the same at any thread count and on any machine; a pass
that finds the thread still at work waits for it. A body whose fracture is
being worked out takes no further damage meanwhile, so that the fracture is
found in the grid it is applied to: the hits on it are kept where they
struck the body, up to 512 of them, and the holes that reach it are kept
for it, and both are added by the pass that applies its fracture, which
starts the next. A grid a game writes while its fracture is on its way is
analysed again by the pass that applies it.

The thread also builds the collision data the fracture leaves behind, so
that the step that applies it only hands it over. That of every piece is
built from the piece's grid and weighed. That of what stays in the body is
the data the body has with the cleared cells emptied
(`VoxelCollision::clear`), which costs the cells that came away and reads
no other. The collision data of a building is tens of megabytes, so it is
not copied for every hole: a static body whose data is replaced
(`Static::replace_voxels`, which keeps the shape, its contacts and the
sleeping bodies away from the change as a patch in place does) hands the
data it had back to the thread, which makes the data after the next
fracture out of it by emptying the cells of the last two, and the two sets
of data of a body take turns. Only the first fracture of a body copies its
data, in parts on the threads of the analysis.

`Fracture::analyze` costs what the damage and the shape of the grid call for,
not the grid's volume. `Damage` only notes the impacts of a step. Their
stress is worked out when the fracture is analysed, and only for impacts
that can break something: impacts whose reach overlaps are taken together,
and a group whose peak stresses together stay below the strength of the
weakest material the grid holds (`Grid::weakest_strength`) is dropped
without a cell being read, which is most of the contacts of a pile at rest.
For the others the most stress each cell can take is bounded from its plain
distance first, and the ragged distance is worked out only for the cells
that bound says can fail. The wobble of the ragged distance is a parabola
shaped like a sine, not a library sine, so it costs a few multiplications
and gives the same bits on every machine. A hole lists the cells it removes,
row by row inside its ball.

The flood fills run over runs of consecutive cells along x instead of over
cells: runs that share an x in neighbouring rows are joined, and a group is
its runs, in grid order. A solid chunk of a million cells is a run or two a
row, so a small crater in it joins a few thousand runs. The groups, their
order and what is kept are the same as a flood from every cell gives. Rows
are read eight cells at a time, and the grid is not copied to take the failed
cells out: only the rows that hold a failed cell are.

A grid that a fracture has kept or cut out is known to be one group, until a
cell of it is written. `Fracture::analyze` then does not search the whole of
such a grid for what came loose. The failed cells are told apart into sites,
cells within 12 of each other on every axis being one site, so a building
hit at both ends in one step is searched around each hit and not across
everything between them. There are up to 64 sites: a building that a rain
of debris strikes in dozens of places keeps a small box around each, where
fewer sites would unite far hits into boxes of millions of cells. The box of each site is grown by a margin of 6
cells and what is left inside is grouped: a group that does not reach the
outermost layer of its box lies wholly inside it and has come loose, and
when the groups of a box that do reach it are one group, or a flood of the
cells just outside the boxes finds them joined, they and everything outside
are the group the body keeps. A box whose groups could not be shown to be
joined is grown alone, to 16 and then 40 cells, while the boxes that stayed
as they were keep the groups found in them and, once found joined, are not
flooded again; only when that does not
tell, as when a wall is cut in two, or when the boxes come to more than a
quarter of the grid, is the whole grid searched. The flood visits at most
one cell for every 256 of the grid, since a whole search reads rows a word
at a time and is cheaper than a long flood; it takes its cells nearest the
boxes first from one queue a distance, in the order they came (`Frontier`),
and only asks which box a cell lies in where the cell is in or beside one.
A search of a box of four million cells or more, which a whole building is,
cuts and joins the runs of the box in slabs of layers, a slab a thread up to
eight, and then joins the slabs at their seams: a group is named by its
first run whichever runs were joined first, so the groups are those one
thread finds. The groups, their order, the
retained one and the cells left are the same either way; a hit on a block of
seven million cells costs the few thousand around the crater. A grid a game
filled is searched whole the first time it breaks, which is also when
anything in it that was never joined to the rest comes away.

### Structural integrity

Connectivity alone lets a building hang from one brick. A static voxel body
that is held, by `anchor_below` or `anchor_sides`, also has to carry itself:
once destruction has touched it, it is asked whether every part of it can
still pass its weight on to the ground, and the parts that cannot come away.
Nothing is switched on per body, and an undamaged body costs nothing.

The question is put to a coarse model of the grid (`voxel_grid::Structure`):

- The grid is taken as blocks of 4, 8, 12, 16, 24, 32, 48 or 64 voxels a
  side, the smallest size of which no more than 12,000 blocks hold voxels. A
  ten storey building of five million voxels is about 10,000 blocks of 1.2 m.
  A block weighs what its voxels weigh, and a block with an anchored voxel
  is the ground.
- Where voxels of two neighbouring blocks face each other across the shared
  face there is a bond. It passes weight from one block to the other up to
  the area of those voxel pairs times the mean of their materials'
  `strength`, times ten when the weight presses down through it, a quarter
  when it hangs from it, and 0.12 when it is passed sideways.
- The structure stands when all the weight can be routed to the ground
  through the bonds, none carrying more than it may. That is a maximum flow
  (`voxel_grid::flow`, Dinic's algorithm on whole newtons). When it cannot,
  the bonds that are full bound the blocks that have nowhere to put their
  weight, and those blocks are not held.

This is the lower bound of limit analysis with the moments left out. It asks
whether some way of carrying the weight exists, not how the weight is shared
between the ways, so a hole knocked in a wall leaves the wall standing with
its weight going round the hole, sustained fire at one spot digs one hole,
and nothing unzips bond by bond because a stiff path took more than its
share. An earlier model solved the elastic equilibrium of the blocks as a
frame and broke the most strained bonds in turn; it brought a building down
from a hole in its roof and was removed.

The flow tells whether weight can be passed on, not what lever it has, so
parts that jut out are judged a second time. The blocks that are held, but
not by what stands under them alone, are gathered into parts that hang
together: a balcony, a floor between walls, a wall above a hole. The weight
of each block times how far sideways it lies from where its part is joined
to what stands by itself is the moment of the part; the joint resists with
what its bonds hold pulled apart times half its height. A part whose moment
is more tips, all of it: a shelf of concrete 0.8 m thick holds at 2.4 m and
snaps off at 4 m, where one 2.4 m deep holds. This is a coarse stand-in for
bending: the part goes whole, not at the section a beam would crack at.

No building a game ships was designed by an engineer, and the strengths of
the palette are far below those of real masonry. So a structure is first
calibrated on the body as it was before the damage: while some of it would
not be held under twice its weight, the bonds that bound that part are made
to carry twice what they did, up to sixteen times, and what is not held even
then, something set down loose in the grid, is left out for good. A
structure stands as it was built, with a margin of two, and what comes down
is what has lost enough of what held it.

The blocks that are not held are severed from the rest, voxel by voxel and
not along the faces of the blocks. Every block is given a part: held, or one
of the chunks that come away; twelve blocks or more that come away together
are chunks of about 7.2 m, each the blocks nearest one of a scatter of
points, so the chunks differ in size and shape. A voxel is of the part of
the block it lies in once it is moved by a smooth drift of up to a block, in
waves a few blocks long with a finer roughness on top, and where two voxels
of different parts touch, the one of the part that comes away goes as dust:
a layer one voxel thick, along a surface that wanders, so the edge a break
leaves on a wall or a roof is neither a straight line nor a stair of
blocks. Blocks that are the ground lose nothing. The voxels are found by the
thread that finds the fracture, on four threads, about 25 ms for half a
building.

A held structure cracks before it lets go. The step that finds it broken
hands the fracture only patches of the breaks, a little more than half of
them, so cracks one voxel wide open where it is about to come apart while
the parts still hang together; the next fracture severs the rest, twenty
four steps after the cracks showed. The fracture then finds what came loose
by connectivity, as above, and makes bodies of it. Pieces that are still
held are watched in their turn. Nothing leans or sags before it lets go: a
part is rigid until it is severed.

What rests on a structure loads it. After every step the force each rigid
body presses on a watched body with is taken from the contact impulses,
gathered in patches of 0.8 m of the body's frame, and smoothed over about
five steps. Only a body slower than 0.5 m/s counts, and never for more than
its own weight: what falls onto a structure strikes it, which is the
business of the crush, and loads it once it lies. A body that falls asleep
where it lies goes on pressing; one that is awake and no longer touches
fades. The forces are added to the weight of the blocks within 1.2 m of
where they act, and the structure is judged again when their sum has changed
by a fifth and 20 kN. A floor that rubble piles up on gives way when the
pile is more than it bears.

A loose body is rigid while it flies, and is looked at when it lands hard:
one whose box holds 27 m³ or more, that closes at 2 m/s or more and stops
2000 kg or more against what it struck. It is taken as blocks of at least
1.6 m of which those at the points it touched are the ground, under its
weight times one plus 0.68 for every metre a second it closed at, at most
eight times, and judged by what its materials hold, with no calibration.
What cannot pass that on to the points it landed on is severed one voxel
thin, so a slab that lands flat stays whole and a tower that lands on its
end or a floor that lands on a wall breaks. A body is looked at once in
thirty steps.

The work is done on a thread of its own (`voxel_stage::structure`, the
thread `voxel structure`), on a picture of the grid that is let go as soon
as it is read. A pass hands over at most three structures at a time and the
pass six steps later collects what was found, waiting if the thread is not
done. The first piece of work reads the grid, about twenty milliseconds for
a building, each of the next takes one step of the calibration, and from
then on each judges the structure once, four to six milliseconds for ten
thousand blocks. The breaks join the damage of a step, and the fracture
that severs them takes a lane of its own with a thread of its own, applied
twenty-four steps later and not three: it searches a whole building for
what came loose and builds the collision data of pieces as large as houses,
which takes about 130 ms. A held structure takes the lane twice, for its
cracks and for its breaks. What breaks and when follows from the steps
alone, as with every fracture.

Seen on a ten storey tenement of 5.3 million voxels, headless at 1664x936:
a stone through a wall, eight seconds of laser or fifteen of missiles or
grenades at the roof, twenty seconds of missiles at a ground floor corner
and fifty-five at one spot of the front each leave a hole and what the hole
undermined on the ground, and the building standing without a mark
elsewhere, at 4 to 8 ms a frame on average and 6 to 12 ms at the 99th
percentile. With a third or half of the ground floor cut away the part above
cracks, comes down as rubble within seconds and the rest stands with its
rooms open (9 ms on average, 19 to 21 ms at the 99th percentile; the worst
frames, 30 to 55 ms, are the two that hand the voxels of the cracked and of
the new chunks to the renderer). With a whole storey cut out halfway up, the
storeys above come down onto those below, which stand under the rubble (11
and 25 ms). Measured when a break still took up to a dozen layers of voxels
and not one, 5% of the voxels of the whole building were gone as dust after
the third, 8% after the half and the storey, and 3% after fifteen seconds of
grenades at the roof.
`crates/voxel_grid/examples/structure_bench.rs` times the model on a
building of its own.

`crates/voxel_stage/examples/physics_stress.rs` runs piles, wrecked walls,
resting scenes, cratered terrain and buildings blown apart with holes
(`blast`) headless and prints the time per step and
per phase, with a checksum of the final poses that must not change with the
thread count:

```sh
cargo run --release -p voxel_stage --example physics_stress -- pile 3
```

`Scene::destruction_stats` returns `DestructionStats`: the impacts, failed
voxels and bodies created by the last step.

## Water

`Scene::step_physics` first steps the [water](api/scene/water.md) of the
scene by the fixed step and then, before the bodies move, applies its forces.
For each dynamic voxel body, in handle order, up to ten samples are taken
along its longest side. A solid voxel sampled under the surface stands for a
block of the sampling stride, and gets the weight of the water that block
displaces, upwards, scaled by how much of the block is under, and a drag
towards the water's velocity proportional to the displaced mass, both through
`Rigid::apply_force` at the voxel's world position. The water itself is a
plain function of its own state and the step, on the main thread, so the step
stays deterministic. A sleeping body is left asleep, and so is a body that the
water carries less than nine tenths of and that has all but stopped, so what
sinks comes to rest. The lift is taken at where a voxel will be after the
step, which damps bobbing, and scaled down to at most 1.6 times the body's
weight; the drag is scaled to remove at most 15% of the body's slip in the
step, low enough that drag at a body's corners cannot spin it up. Together
they keep a body far lighter than water from bouncing on the surface. A
sampled voxel near the surface that moves up or down shifts water into or out
of the columns under it, which is what makes waves.

## Ray queries

`World::ray_cast` is the public immediate-query boundary. It first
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

`cargo test --workspace` at the repository root runs the crates' own tests.

`cargo run --release -p voxel_physics --example bench -- --threads N
--repeats R --scene NAME` steps scenes of voxel bodies like a demolished
building's (`pile`, `debris_burst`, `wall_crash`, `collapse`, `hulks`,
`spinners`, `towers`) and prints, for each, the time of the steps, the mean
time of each phase, how many thrown slabs sank into or passed through each
other and how many bodies cut into or went through a static wall or the floor,
and a checksum of the
final poses, which is the same at every thread count. `--threads 0` picks
the thread count as a game does.

See also: [Architecture](architecture.md), [Rendering](rendering.md).
