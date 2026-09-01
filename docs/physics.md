# Physics

How collision and the solver fit together, and the failure modes that are not
obvious from either file alone.

The algorithm, parameters and per-function contracts are documented in the
headers under `physics/`: `broadphase/`, `narrowphase/`, `manifold/`,
`island.zig`, `solver/` and `query/`. This file covers what spans them, and what
has already gone wrong.

## Body kinds

`Body.Kind` has four values, and only one of them is simulated.

| Kind | Integrated by | Inverse mass | In contacts | In islands |
|---|---|---|---|---|
| `static` | nothing | 0 | as the second body | no |
| `dynamic` | the solver | `1/m` | both sides | yes |
| `kinematic` | `World.step`, from its own `vel` and `omega` | 0 | as the second body | no |
| `sensor` | nothing | 0 | never | no |

**Kinematic** is a body code drives. `World.step` advances it from its own
velocity as the first phase of the frame, so contact generation, the solve and
the sensor pass all see this frame's pose. Its inverse mass is zero, so it
pushes what it runs into and nothing pushes it back, and it never sleeps or
settles. `World.collapse` skips it: a platform that came apart under its driver
would be a surprise. Set `vel` and let the frame move it. Setting `pos` directly costs
more than a frame of staleness: `integrate` skips a body whose `vel` is zero,
which takes `disturbOverlapping` with it, so the body never wakes the sleeping
rubble it moves into; and `velocityAt` then reports zero to every contact
against it, so it pushes nothing and carries nothing. See AGENTS.md invariant 33
and `simulation/character.zig`.

**Sensor** is a trigger volume. It has voxels, so it has a shape, but it appears
on neither side of a contact — so it cannot receive an impulse, cannot transmit
one, cannot join an island and cannot hold a body up. `World.step` ends with a
sensor phase that fills `World.sensor_events` with one `(sensor, other)` pair per
overlap, in slot order, which the game reads after the step returns. Sensors do
not detect each other. `renderer/render_world.zig` skips them, so a trigger volume is
invisible.

The proof that a sensor is inert is a test, not an argument: `World`'s "a sensor
reports what overlaps it and applies no impulse at all" drops the same body
through a world with a sensor and a world without one and compares `pos`, `vel`,
`rot` and `omega` bit for bit, every frame.

## Collision model

Collision is voxel against voxel. There is no convex hull, no GJK, no EPA and no
shape conversion, so a body created this frame collides immediately — which is
the whole point for a destruction engine.

Each **surface voxel** of a moving body is an oriented box one voxel across,
tested against the other body's occupancy grid. Its centre is probed against the
grid; `probe.voxelExtent` supplies how far the box reaches from that centre
towards the surface it found, and the separation is the difference.

The extent is the box support function: `half * (|x| + |y| + |z|)` of the
contact normal rotated into the body's frame. Half a voxel along any of the
body's own axes, `sqrt(2)` times that edge-on, `sqrt(3)` times that corner-on.
It depends only on the rotation, so one value covers a whole body against a
plane, and three cover a whole pair.

**This is not a detail.** A model that used a fixed radius — which this one did —
lets a turned voxel push its corner `half * (sqrt(3) - 1)`, about a third of a
voxel, through a surface before it generates any contact at all. Bodies come to
rest visibly buried, and once they sleep nothing ever pushes them out again,
because contacts are only generated for awake dynamic bodies.

`probe.probe` returns the signed distance and push direction for one point:

- Point inside a solid voxel: measure to the nearest **exposed** face. Faces
  with more solid behind them are ignored, so a voxel resting on a wall is
  pushed out along the surface rather than sideways through it. A point inside a
  fully enclosed voxel returns null, because there is no direction to push it.
- Point in empty space next to a solid voxel: measure the gap, giving positive
  distance.

The normal it returns is always one of the *other* body's face normals, so the
push direction is the surface being rested on rather than a direction derived
from both shapes. That is what makes this cheaper than SAT between two boxes,
and it is the physically right normal for a voxel lying on a surface.

Both the normal and the extent are frozen for the frame, as the separation is.
The solver re-derives separation from the anchors each substep but keeps the
frame's normal and extent; next frame's `generate` refreshes all three.

## Where a contact acts, and why small debris lies flat

`solver.surfaceArm` puts the contact point at the voxel box's **centre of
pressure**: the face centre while the box lies square against the surface,
migrating towards the corner as it tilts and arriving there at `tip_tolerance`.

A body many voxels across would tip without this, because its contact *manifold*
comes from the spread of its own voxels — a slab resting at an angle makes a
contact per voxel along its low edge. A body **one voxel across** has no spread:
one contact, and if it sits directly under the centre of mass the normal force
makes no torque at all, so the voxel balances on a corner for ever. `World`'s
debris phase then settles it and the pose becomes permanent scenery, which is
what shot-up foliage used to leave behind.

Two things had to change together, and neither works alone. Measure it with the
alignment between the body's own axes and the world's -- 1 is square on a face,
0.71 is balanced on an edge, 0.58 on a corner. A voxel dropped at each starting
tilt, worst alignment over starts from 11 to 86 degrees:

| | worst alignment |
|---|---|
| contact under the voxel's centre, `angular_friction_radius` half a voxel | 0.58 |
| centre of pressure, friction half a voxel | 0.58 |
| centre of pressure, friction a tenth of a voxel | 0.61 |
| centre of pressure at `tip_tolerance` 0.25, friction a twentieth of a voxel | **1.00** |

The friction lever matters because at half a voxel the Coulomb limit on rotation
is several times the tipping torque one voxel can generate: the offset exists,
and friction cancels it.

Beware measuring this as the angle of the body's up axis from vertical. That
reads 89 degrees for a cube lying on a side face and also for one balanced on an
edge with its up axis horizontal, so it scores the second as a success.

The offset is clamped rather than stepped for a reason worth recording so it is
not tried twice. Moving the contact to the box's true support *vertex* looks
right and is unstable: all four bottom corners of a square-on box are
equidistant from the plane, so the vertex jumps half a voxel sideways on an
infinitesimal tilt, and the jump injects energy every substep. Measured that
way, a rolling voxel held `omega` 0.5678 unchanged after 2400 frames and a
tumbling one 1.39 rad/s after 40 seconds -- perpetual motion, not settling.

## Speculative contacts

Contacts are generated up to `probe.speculative_margin` (half a voxel)
*before* touching, with positive separation. The solver only resists motion that
would close the remaining gap.

This is load-bearing, not an optimisation. Without it the contact set flickers:
a resting body alternates between "no contact, free fall" and "deep penetration,
large push-out". Warm starting then amplifies the wobble into a launch. Bodies
also never sleep, because each new contact starts from zero impulse and kicks
them awake.

Symptom to watch: `warm_start_hit_rate` low on a settled scene.

## Pairs and the ground

Only dynamic, awake bodies act as the first body. Every other body but a
`.sensor` is tested against them, so a dynamic-dynamic pair is generated in both
directions and produces two sets of contact points. That is acceptable — extra contact points
between the same pair are physically harmless.

The ground plane at y = 0 is not a body. Contacts against it use
`Contact.ground` (`Body.Id.none`) as the second body and the solver treats them
as one-sided against infinite mass.

Broadphase asks `World.bvh` for the bodies whose world box overlaps the first
body's, so pair finding is `O(awake bodies * log bodies)`. The tree is a
`physics/collision/broadphase/bvh.zig` built at the index phase, immediately before this one, and
candidates come back in slot order -- so the contact list is the one an all-pairs
scan in slot order would produce, entry for entry. `broadphase_aabb_tests` and
`broadphase_candidates` are what it costs; see `docs/profiling.md`.

## Contact reduction

Contact generation is per voxel, so two flat faces resting on each other produce
one contact per voxel of overlap: a 3x3 face is nine contacts that share one
plane and say one thing. `manifold.reduce` runs between generation and the solve
and coalesces them, per body pair, per contact plane, to at most four points.
The solver's input changes; its formulation does not.

Two contacts share a plane when their normals agree to
`config.manifold_normal_cos` and their plane offsets to
`config.manifold_plane_tolerance` (a quarter of a voxel, so two voxel layers of
one face never merge). A group of four or fewer contacts keeps every point; so
does a contact that matched no plane once its pair held `max_planes_per_pair`
of them. Nothing is force-fitted onto a plane it does not lie on, and a
fractured or curved surface therefore comes out as many small planes rather than
one wrong one. `unreduced_fraction` is what that costs.

The four points are the deepest contact, the point furthest from it, the point
spanning the widest triangle, and the point making the widest quad. Two details
in there are load-bearing:

- **The deepest point is chosen with a tolerance.** Contacts on a flat resting
  face differ in depth only by solver noise, so a strict comparison makes the
  anchor flicker between them from frame to frame, every point downstream of it
  move, and every one of them start cold. Separations within
  `config.manifold_depth_tolerance` are ordered by identity instead.
- **The survivors are emitted in contact list order, not in the order they were
  chosen.** This one is not an optimisation. The solver is sequential, so the
  order it visits a plane's points in is part of the result: emitting the four
  corners in selection order -- corner, opposite corner, corner, corner -- rocks
  a resting body where a sweep across the patch does not. Measured on `pile`
  with *no points dropped at all*, selection order alone raised
  `max_penetration` from 0.0002 m to 0.03 m and left the heap awake after 450
  frames that it used to settle in. If you change how points are selected, do
  not change the order they come back in.

The widest-quad test uses signed area outside each edge of the triangle, not
absolute area. With absolute area a point *inside* the triangle scores as if it
widened it, and an edge midpoint ties with the true fourth corner -- which
leaves the support polygon a triangle and lets the body rock about its diagonal.

Manifolds and their points live in `config.budget.manifolds` and
`config.budget.manifold_points`. Overrunning either drops the excess and counts
it, per AGENTS.md invariant 4.

## Materials at a contact

A contact touches two materials, and `narrowphase.generate` resolves the pair once,
at generation time, storing the two coefficients on the contact. The solver never
looks a material up: the substep loop runs `config.substeps` times plus a relax
pass, and a lookup there would be paid over and over for an answer that cannot
change within the frame.

The rules, both in `voxel/material/contact.zig`:

- **friction**: the geometric mean, `sqrt(a * b)`. A slippery surface drags a
  grippy one towards it.
- **restitution**: the larger of the two. The bouncier surface wins.

The ground plane at y = 0 is not a body and has no material, so a ground contact
carries the coefficients of the body's own surface voxel, uncombined.

The values are chosen to be visibly different rather than subtly so, because the
point of the two materials is to be told apart in the window: concrete
`friction 0.7`, `restitution 0.0`, `min_fragment_voxels 4`; wood `friction 0.45`,
`restitution 0.15`, `min_fragment_voxels 2`. Concrete's friction was 0.6 as a
global, so raising it moved every concrete scene: on `pile`, `contacts_per_frame`
fell from 847.9 to 748.5 and `awake_fraction` rose from 0.836 to 0.841, with
`warm_start_hit_rate` up from 0.302 to 0.321 -- the contact cache keys are
unchanged, so warm starting was not disturbed.

Adding a material or changing a coefficient changes simulation results, the same
way a `config` constant does. Material indices are persistent data: entries may
be appended, never reordered.

## Warm starting

`manifold.Cache` keys accumulated impulses on `Contact.PointId`: the two body
handles, the face of the *reference* body the contact rests on, and the voxel
cell of that body's lattice the contact point falls in. The reference body is
`b`, or the world lattice for a ground contact. Generation computes the identity
and leaves the contact cold; `reduce` seeds the points it keeps, so only a point
that reaches the solver is ever warm started or captured.

The identity is geometry and nothing else, so it survives a reordered contact
list, a body waking, and the destruction of a voxel elsewhere on either surface.
A contact point is a surface voxel centre, so it sits mid-cell while the two
lattices are aligned: the pair can slide half a voxel before the cell changes,
and a slide that crosses a cell boundary loses that point's history and no
other's. Two points of one manifold that fall in the same cell share an entry;
`capture` keeps the first and both warm start from it.

Two consequences worth stating rather than discovering:

- **A manifold whose supporting voxels are gone is not generated**, so its entry
  is not rewritten and disappears with the next `capture`. Nothing has to hunt
  for it.
- **A fragment collapse split off starts cold.** It carries a new `Body.Id`, so
  every one of its identities is new and none of them matches the cache. There
  is no inheritance by proximity: a fragment is a new body and pays one frame of
  rediscovery.

`World.step` calls `Cache.capture` after the solve, on the manifold points.

## Solver

Substepped sequential impulses with compliant normal constraints.

One frame of `dt` is divided into `config.substeps`. Each substep:

1. integrate velocity (gravity is applied here, not by the caller)
2. warm start: apply each contact's accumulated impulse to the velocities
3. solve every contact once, against the transforms **as they are now**
4. integrate position

After the substeps, one **relax pass** re-solves with the positional bias
disabled, so the separation velocity the bias injected does not survive into the
next frame as bounce or creep.

Then one **restitution pass**, `solver.applyRestitution`, over the same contacts
in the same order. A contact rebounds only when its materials give it a non-zero
restitution, it was closing at more than `config.restitution_threshold` when the
frame's contacts were generated, and it carried load during the solve. The
approach speed is sampled at generation time, before the frame's gravity is
integrated, which is the speed the bounce is measured against; sampling it after
the solve would measure the speed the solver has already removed. The rebound
accumulates into the contact's normal impulse under the same non-negative clamp,
so it can push but never pull.

The threshold is what keeps a resting stack of a bouncy material from bouncing on
its own numerical noise. Lowering it to make a scene livelier trades settling for
jitter, and loosening the sleep thresholds to compensate is the wrong fix.

### Two tests for stillness, and either one is enough

Then sleep bookkeeping. A body counts as still when **either** test passes:

- its furthest point has drifted less than `config.sleep_drift` from an anchor
  pose, measured by `Body.sleepDrift` as the translation of the centre of mass
  plus the arc the outermost voxel sweeps through
- it is slower than `config.sleep_linear` and `config.sleep_angular`

It sleeps once one of them has held for `config.sleep_time` continuously.

**Neither test works alone, and they fail on opposite scenes.** Both failures
were measured here, in that order:

- *Jitter.* A pile never fully converges, so a body at rest keeps a small
  oscillating velocity for ever. On the demo scene debris swung between 0.02 and
  0.11 m/s either side of the 0.05 m/s threshold, so a couple of bodies exceeded
  it every frame, reset their timers and never reached the half second. Eleven
  bodies and 177 contacts stayed awake indefinitely. An oscillation goes nowhere,
  so only the drift test sees through it.
- *Creep.* A settling heap flows for a long time at a speed too low to see.
  Drift is measured from an anchor and grows monotonically while the timer runs,
  so any non-zero creep rate trips it eventually: on the drift test alone the
  `pile` fixture took four times as long to settle and never quite reached zero
  awake. Only the speed test settles that.

Because `merge` and `settle` both require a *sleeping* body, either failure gates
the whole debris pipeline: rubble stops coalescing and stops returning to static
geometry, so body count only grows. Jolt's sleep test spheres are the drift half
of this, arrived at for the same reason.

The drift threshold has wide margins. A resting body drifts under 0.4 mm; ten
times larger than `sleep_drift` and a voxel freezes on its corner instead of
finishing its tip onto a face, which `solver`'s "a voxel dropped corner-down
settles on a face" test catches.

Anything that moves a body without the solver having moved it must call
`Body.anchorSleepTest`, or the next check reads the teleport as drift.
`recomputeMass` is exempt: it shifts the anchor by the same amount it shifts
`pos`, because removing voxels moves the centre of mass without moving any
material.

### What still does not settle, and what it is not

A dense heap of several hundred bodies takes tens of seconds to go quiet, and no
threshold in this section fixes it. Measured on 512 loose cubes dropped into one
pile, it drains from 512 awake to 74 over 1500 frames while `max_penetration`
holds around 0.05 m.

**`warm_start_hit_rate` is not the culprit, although it looks like one.** It
reads 0.29 on that heap, and a first diagnosis took that for a flickering contact
set. It is not. Counting the points the cache actually stores each frame gives
almost exactly the same figure -- 0.290 captured against 0.293 warm started, and
so on every frame -- so the cache finds *everything* it kept. The gap is that
only about a third of contacts end a frame carrying any impulse at all: the rest
are speculative, generated inside `probe.speculative_margin` without ever
touching, and they have nothing to warm start from. Of the contacts that do carry
load, roughly 85% are warm started. **Read `warm_start_hit_rate` against the
share of contacts that are speculative, not on its own.**

What is left is plain convergence. Two experiments, both measured and neither
shipped:

- *Damping slow bodies.* Removing a fifth of the leftover velocity each frame
  from anything below 0.2 m/s takes the heap from 74 awake to 19. It also freezes
  a voxel on its corner instead of letting it finish tipping onto its face, and
  changes what a bouncy material does -- `solver`'s "a voxel dropped corner-down
  settles on a face" and "a bouncy material rebounds harder than a dead one" both
  fail. Backed off to thresholds those two tolerate, it takes the heap to 88
  awake, which is no better than leaving it alone.
- *More substeps.* `config.substeps` at 16 takes the heap from 74 awake to 5, and
  raises the warm-start rate to 0.41. It also breaks the same two tests, because
  `contact_hertz`, `restitution_threshold` and `angular_friction_radius` were all
  tuned at 8, and it doubles the cost of the solve.

So the lever is solver convergence and it is a tuning project across coupled
constants, not a bug with a fix. Worth knowing before reaching for the sleep
thresholds again: they are not what is holding a big heap awake.

Normal constraints are compliant rather than rigid, because a rigid constraint
is unstable at the mass ratios this engine produces. The coefficients are derived
per substep by `Soft.make`, which documents each one; `config.contact_hertz` must
stay well below `substeps / (2 * dt)`.

Two details are easy to break and cheap to state:

- Contacts store anchors in each body's **local** frame and recompute separation
  from the current transforms every substep. Freezing separation at frame start
  is what makes substepping pointless.
- `tangentBasis` must stay deterministic for a given normal, because friction
  impulses accumulate against those axes across substeps *and* frames.

## Islands

`physics/dynamics/island.zig` partitions each frame's contacts into islands: groups of
dynamic bodies coupled by contacts, with no contact crossing between two of
them. A contact joins its bodies only when both are dynamic, so a static body
and the ground plane -- neither of which an impulse can move -- never carry a
constraint from one island to another, and every dynamic body is a member of
exactly one island even when it has no contacts at all.

The solver advances one island through the whole substep loop at a time. That is
the same result the whole list in list order gives, because nothing an island
does is visible to another, and it is what lets `solver.stepThreaded` advance
several at once.

How much that buys depends on the scene, and the profiler says which case you
are in: `largest_island_fraction` near 1 means one heap of coupled bodies and no
concurrency to find.

## Where an impulse becomes damage

`destruction/impact.zig` is the frame's tenth phase and the only place a
collision breaks anything. It walks the solved manifold points and asks, of each
side of each contact, whether the voxel there survived.

Three things make one decision:

- **The closing speed.** A contact closing slower than `config.impact_speed_min`
  does nothing at all. This is not a refinement, it is what makes the phase
  usable: reduction gives one contact plane at most four points, so those four
  points carry the whole weight of whatever is resting on that plane, and a rule
  that read the load alone would quietly grind a settled structure away. Gating
  on speed means a settled scene produces the numbers it produced before the
  phase existed.
- **The force.** `Contact.peak_normal_impulse` over `config.dt`, in newtons. The
  peak, not the final accumulated impulse: the solve's relax pass drives the
  accumulation back towards zero and reaches zero at a contact the frame ends
  separating, which is exactly the bounce worth breaking something over.
- **The material.** `physical.strength` is a load in units of the weight of one
  voxel of the same material, so the capacity of one voxel is that multiple of
  `density * voxelVolume * |gravity|`. At `voxel_size` 0.1 that is about 9.4 kN
  for concrete, 4.7 kN for brick, 1.5 kN for glass, 0.6 kN for wood and 47 N for
  sand.

A force past capacity breaks material off the surface. The blow does not remove a
sphere: it spreads over the lattice as

    stress(r) = force / (1 + (r / config.impact_stress_radius)^2)

-- the full force on the voxel it landed on, half of it one
`impact_stress_radius` away -- and **every voxel it reaches is failed against the
capacity of its own material**. `reach`, derived from the struck voxel's
capacity and clamped at `config.impact_radius_max`, only bounds how far the blow
can break anything at all; what it takes away is decided voxel by voxel.

So a crater is a sphere only where the material is uniform. A steel lintel stands
in the middle of a hole blown through the glass around it, and the same blow digs
further into plaster than into stone. Both sides of the contact are resolved this
way, so one collision can shatter the glass and leave the steel behind it
standing.

### Rubble

Broken material is thrown, not deleted. Each crater is split into octants about
its own centre, and each octant leaves as a rubble body through
`fracture.detach` -- the same function a collapse fragment is made with, so a
chunk keeps its materials and its place in the world and gets its own mass,
centre of mass and inertia tensor from `physics/mass/properties.zig`. Octants
rather than one ball of material, because eight wedges read as shards and one
sphere reads as a bubble.

A chunk leaves with the velocity of the body it broke off, taken at its own
centre of mass, plus `config.impact_debris_kick` of the closing speed along the
contact normal. **Momentum is not conserved across an impact.** The impulse that
shattered the material also threw it, and the solve does not track that, so the
kick is the one number standing in for it. At zero, debris simply drops away from
what it broke off.

An octant below its material's `fracture.min_fragment_voxels` is dust instead,
exactly as a collapse component that small would be, and so is one refused for
`config.budget.impact_debris` or `config.budget.fragments`. Either way the voxels
leave the surface: a budget decides whether they become a body, never whether the
hole appears. `dust_voxels` counts both cases, and the sum of every body's voxels
plus `dust_voxels` is what a test pins.

Rubble is left dirty, so the next frame's collapse relabels it and an octant that
came away in two disconnected pieces becomes two bodies. From there it is
ordinary debris: it falls, sleeps, and the debris phase merges it into its
neighbours and settles the pile back to static geometry.

### The chain

On a body it damages the phase writes voxels, `Body.dirty` and `Body.wake`, and
nothing else -- see AGENTS.md invariant 25 for why it must not also take the
impacting body's speed away. It leaves those bodies dirty, so the next frame's
collapse is what turns a severed component into a falling fragment. That is the
whole chain: a contact impulse breaks voxels, the broken voxels leave as rubble,
the relabel finds what no longer holds together, and every new piece gets its own
mass properties.

What it is not is a stress model. Nothing here fails under a load that is merely
sitting still; see `docs/architecture.md`.

## Ordering and determinism

Contacts are solved in list order, and contacts sharing a body are not
independent, so within an island the order determines the result. Splitting the
frame across threads never changes that order: the contact list is concatenated
in body-slot order and each island keeps its slice of it in list order.

Solving *inside* one island in parallel would require graph colouring, which
does change the order and therefore the numbers. It has not been done.

## The character controller

`simulation/character.zig` is the one thing in the engine that drives a body
itself. It is an axis-aligned box on a `.kinematic` body: `step` sweeps it
through the world with `query.sweep`, slides the remainder along what it hits,
classifies each surface by the angle of its normal from up, snaps back down to a
floor it has just left, and probes up-forward-down over a lip too low to need a
jump. It then writes `Body.vel` and lets the kinematic phase apply the pose.

Three things about it are not obvious from the file:

**It owns its own collision, completely.** A kinematic body is never a first
body, so it is never offered the ground plane at y = 0 and never generates a
contact of its own; see AGENTS.md invariant 34. Everything that stops the box is
a sweep the controller issued.

**It is nearly free.** Standing in a room costs the narrowphase nothing, because
the box only ever appears as the *second* body of a pair. What it costs is
queries: roughly six to ten sweeps per fixed step, which land in `queries` and
`query_rays` rather than in `simulate`.

**`sweep` resolves no penetration**, so recovery is separate and uses
`probe.probe` per sampled point of the box. `probe` reaches one voxel past a
surface, so a box buried deeper has no face to push against and is lifted along
up instead. That is a cheat, and it is the only answer that always terminates.

## Queries

`physics/world/` answers spatial questions on the CPU: `raycast`,
`raycastAll`, `sweep`, `overlapAabb`, `overlapSphere`, reached through the
wrappers on `World`. Contracts, units and complexity are in that module's
header; what follows is what spans it and the rest of the engine.

**A query is illegal inside a `World.step` phase**, and `World` asserts it.
Collapse creates and destroys bodies mid-step and refresh rebuilds derived data
mid-step, so an answer taken there describes a world that half exists. The legal
call sites are the game's `input` hook, the entity update hook, and anywhere
else between steps. `Character.step` is one of those, and issues most of the
queries the frame makes.

**Voxel traversal is duplicated.** A query at `.voxel` precision runs the same
mip-skipping DDA that `traceBody` in `shaders/raymarch.comp` runs on the
GPU, over the same `Chunk.mip` pyramid. That duplication is the price of
retiring the pixel readback — see `docs/rendering.md` — and the two have to stay
in agreement: a shot the eye can see connect has to connect. Change one and
change the other.

**The broadphase is the same tree the contacts use.** `Candidates` in
`physics/world/` is the single body-candidate step every query goes through,
and it walks `World.bvh`. A ray or swept box is tested against each node's box
before its children are opened, and a volume query against the query region;
both are conservative against the finer test that follows, so the answer is a
scan's. `query_aabb_tests_per_ray` counts node and body boxes together.

**A query rebuilds the tree when the world moved under it.** `World.step`,
`addBody`, `removeBody` and `carveSphere` all mark the index stale and the next
query rebuilds it. A voxel edit applied straight to a `Body` through
`Body.fillBox` does not, because the world never sees it: follow one with
`World.invalidateIndex`. See AGENTS.md invariant 21.

**Nothing allocates.** Single-hit queries return an optional by value; multi-hit
queries fill a caller slice and report what did not fit in `Results.dropped`,
which is a number and not an error, per AGENTS.md invariant 4.

## Continuous collision

`narrowphase.generate` uses selective linear continuous collision detection. A
dynamic body whose translation plus outermost-point rotational arc crosses its
smallest world half-extent in one frame is fast enough to tunnel, so its BVH
query covers the swept bounds instead of only the frame-start box. Each of its
surface voxel centres is then sampled through the candidate body's lattice at
half-voxel intervals using relative point velocity. One-voxel geometry cannot
fit between samples.

A swept hit becomes a speculative contact whose solver anchors stay at the
frame-start pose and whose reported point is the sampled impact position used by
reduction and damage. Its separation includes the distance to the hit and
subtracts the existing half-voxel `speculative_margin`. That allowance matters
because the solver integrates position after each contact solve: aiming at
exactly zero gap lets a 22 m/s stone spend its final substep about half a voxel
inside a wall. The allowance steals that fraction of the frame instead, and the
next frame's ordinary discrete contact takes over.

Bodies below the threshold keep the original one-probe narrowphase path. This
is both the performance rule and the stability rule: resting contacts retain
their established points, order and warm-start identities. The `projectiles`
benchmark isolates the swept path; compare it with `--threads 1` to measure the
deterministic contact fan-out.

The sweep is linear over one frame. It includes angular speed in the activation
threshold and broadphase growth, but samples the relative velocity at each
surface point rather than integrating both rotations through time. A long body
rotating fast enough to cross geometry can therefore be conservatively offered
to the narrowphase without receiving an exact angular time of impact.

`query.sweep` remains the primitive for code-driven movement. It returns the
first time of impact of an AABB or sphere, and `simulation/character.zig` uses it
to prevent a character walking at `run_speed` from crossing a one-voxel wall.
Regenerating every contact on every solver substep is still not done: it would
cost the narrowphase eight times per frame.

## Known problems

- `garden` is the scene the solve still dominates: 41.9 contacts/frame, 0.24 ms
  of simulation, 85% of it in the solve, and `largest_island_fraction` 0.98 --
  the house, the tree and the crates are one coupled heap, so no number of
  threads touches it. It is the smallest such heap the engine has had, and it is
  still one island.
- `unreduced_fraction` is 0.24 on `mixed` and 0 everywhere else. Where it is
  high the geometry is fractured rather than flat and reduction has nothing to
  coalesce, so the cost there is contact *generation*, not the manifold.
- `pile` ends with 36 blocks asleep-but-dynamic rather than converted to static
  geometry. The heap is at rest -- zero contacts, zero awake -- but the debris
  phase settles a shorter chain of it than it did before reduction, so those 36
  keep paying a broadphase box test each frame instead of becoming static
  geometry. Their cost is not in the solve.
