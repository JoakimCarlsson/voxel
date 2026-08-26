# Physics

How collision and the solver fit together, and the failure modes that are not
obvious from either file alone.

The algorithm, parameters and per-function contracts are documented in the
headers of `physics/contacts.zig`, `physics/solver.zig` and
`physics/query.zig`. This file covers what spans them, and what has already gone
wrong.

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
would be a surprise. Set `vel` and let the frame move it, or set `pos` directly
and accept that contacts were generated against last frame's pose.

**Sensor** is a trigger volume. It has voxels, so it has a shape, but it appears
on neither side of a contact — so it cannot receive an impulse, cannot transmit
one, cannot join an island and cannot hold a body up. `World.step` ends with a
sensor phase that fills `World.sensor_events` with one `(sensor, other)` pair per
overlap, in slot order, which the game reads after the step returns. Sensors do
not detect each other. `render/Scene.zig` skips them, so a trigger volume is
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
grid; `contacts.voxelExtent` supplies how far the box reaches from that centre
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

`contacts.probe` returns the signed distance and push direction for one point:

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

Contacts are generated up to `contacts.speculative_margin` (half a voxel)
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
`contacts.ground` (`Body.Id.none`) as the second body and the solver treats them
as one-sided against infinite mass.

Broadphase asks `World.bvh` for the bodies whose world box overlaps the first
body's, so pair finding is `O(awake bodies * log bodies)`. The tree is a
`physics/Bvh.zig` built at the index phase, immediately before this one, and
candidates come back in slot order -- so the contact list is the one an all-pairs
scan in slot order would produce, entry for entry. `broadphase_aabb_tests` and
`broadphase_candidates` are what it costs; see `docs/profiling.md`.

## Contact reduction

Contact generation is per voxel, so two flat faces resting on each other produce
one contact per voxel of overlap: a 3x3 face is nine contacts that share one
plane and say one thing. `contacts.reduce` runs between generation and the solve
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

A contact touches two materials, and `contacts.generate` resolves the pair once,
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

`contacts.Cache` keys accumulated impulses on `contacts.PointId`: the two body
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

Then sleep bookkeeping: a body must stay under `config.sleep_linear` and
`config.sleep_angular` for `config.sleep_time` continuously.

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

`physics/islands.zig` partitions each frame's contacts into islands: groups of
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

## Ordering and determinism

Contacts are solved in list order, and contacts sharing a body are not
independent, so within an island the order determines the result. Splitting the
frame across threads never changes that order: the contact list is concatenated
in body-slot order and each island keeps its slice of it in list order.

Solving *inside* one island in parallel would require graph colouring, which
does change the order and therefore the numbers. It has not been done.

## Queries

`physics/query.zig` answers spatial questions on the CPU: `raycast`,
`raycastAll`, `sweep`, `overlapAabb`, `overlapSphere`, reached through the
wrappers on `World`. Contracts, units and complexity are in that module's
header; what follows is what spans it and the rest of the engine.

**A query is illegal inside a `World.step` phase**, and `World` asserts it.
Collapse creates and destroys bodies mid-step and refresh rebuilds derived data
mid-step, so an answer taken there describes a world that half exists. The legal
call sites are the game's `input` hook, the entity update hook, and anywhere
else between steps. `Player.shoot` and `Projectile.step` are both of those.

**Voxel traversal is duplicated.** A query at `.voxel` precision runs the same
mip-skipping DDA that `traceBody` in `render/shaders/raymarch.comp` runs on the
GPU, over the same `Chunk.mip` pyramid. That duplication is the price of
retiring the pixel readback — see `docs/rendering.md` — and the two have to stay
in agreement: a shot the eye can see connect has to connect. Change one and
change the other.

**The broadphase is the same tree the contacts use.** `Candidates` in
`physics/query.zig` is the single body-candidate step every query goes through,
and it walks `World.bvh`. A ray or swept box is tested against each node's box
before its children are opened, and a volume query against the query region;
both are conservative against the finer test that follows, so the answer is a
scan's. `query_aabb_tests_per_ray` counts node and body boxes together.

**A query rebuilds the tree when the world moved under it.** `World.step`,
`addBody`, `removeBody` and `carveSphere` all mark the index stale and the next
query rebuilds it. A voxel edit applied straight to a `Body` through
`voxel/edit.zig` does not, because `World` never sees it: follow one with
`World.invalidateIndex`. See AGENTS.md invariant 21.

**Nothing allocates.** Single-hit queries return an optional by value; multi-hit
queries fill a caller slice and report what did not fit in `Results.dropped`,
which is a number and not an error, per AGENTS.md invariant 4.

## Continuous collision, and what tunnels

There is no continuous collision detection for rigid bodies, and this is the
honest statement of what that means rather than a promise that it does not
matter.

`contacts.generate` runs once per frame, against the frame-start pose, and
generates contacts up to `speculative_margin` — half a voxel — before touching.
The solver then substeps eight times against that fixed contact set. So a
dynamic body tunnels when, in one frame, it crosses an obstacle that was further
than half a voxel away at the start of the frame and thinner than the distance
it travels. At `config.dt` that is a speed of roughly

    (0.05 m + obstacle thickness) / (1/60 s)

so a 10 cm wall stops anything under about 9 m/s and is unreliable above it. A
falling fragment reaches that speed after about a second of free fall, which is
why `pile` and `room_cut` behave: their drops are short and their geometry is
thick.

What is *not* done, and why:

- **Sweeping every dynamic body and clamping its motion.** This would have to
  run between contact generation and the solve, and it changes what the solve is
  given, which changes every recorded number in `docs/profiling.md` and the
  determinism contract that `World`'s "threading the frame changes no result"
  test holds. It is a real change to the frame, not an addition to it, and it
  belongs in its own issue with its own before-and-after bench.
- **Regenerating contacts per substep.** Correct, and eight times the
  narrowphase cost, which is already the second largest cost in the engine.

What *is* done is the primitive both of those need. `query.sweep` returns the
first time of impact of an AABB or a sphere along a direction, and callers that
move things by hand use it: `Projectile.step` raycasts its whole step rather
than sampling the endpoint, which is what stops a grenade at `launch_speed` --
three voxels per step -- from flying through a one-voxel wall. That case used to
tunnel and now does not.

## The stress model, and calibrating strength against it

`voxel/stress.zig` runs at the top of the collapse phase and decides which
voxels are carrying more than their material can. `docs/architecture.md`
describes the pass and where it sits in the frame; the module header states the
contract. What follows is what the model *cannot* say, and what that means for
the numbers it is checked against.

**It is a load path, not a stiffness solve.** Load flows only downhill in graph
distance to the nearest anchor, so two voxels equidistant from an anchor never
load each other. A wall is a stack of independent vertical fibres, each carrying
what stands directly on it. A ceiling divides into catchment basins, one per
support, which is a tributary-area split and roughly right. A doorway is where
it stops being right: the two jambs carry everything above the opening, with
nothing spreading into the wall beside them.

**There is no bending moment.** A cantilever fails where its load arrives at the
anchor, not at the beam root where a real moment peaks. Adding moments needs a
second quantity per voxel and a direction, which is a different model; this one
was chosen because it is one breadth-first search plus one linear walk and has
no convergence question.

**The strength table is calibrated against those artefacts, not against
physics.** `material.physical.strength` counts voxel-weights of the material's
own density, so equal numbers are not equal absolute strength: plaster at 400
carries 400 x 0.8 kg where brick at 1000 carries 1000 x 1.9 kg. The demo house
is the calibration point. Its worst load paths, measured with the front wall
severed, are brick 415, wood 264, plaster 181 and glass 110 voxel-weights, all
of them concentrated in a jamb or a fibre by the artefacts above. Every value in
the table was multiplied by 4 to clear those with roughly a factor of two in
hand, which leaves an intact structure standing and a shot one shedding.

Plaster moved further, from 20 to 400. Twenty was authored before anything read
`strength` and means a plaster wall cannot stand two metres of itself, let alone
carry the floor the demo house hangs on its partition. Every other value keeps
its place in the ordering.

Concrete at 1600 stands about 1600 voxels -- 160 m -- of unbraced column at
`config.voxel_size`, which is not where this model bites. What it bites on is
concentration: a hole shot in the base of a wall reroutes that wall's load
through the voxels beside the hole, and those are what fail. The `cantilever`
and `overload` bench scenes are the two shapes of that.

**Load is levelled across a section before it descends.** Neighbours the same
distance from an anchor even their load out, `config.stress_share_passes` rounds
of it, conservatively. Without that step each path to an anchor carries its own
column alone and nothing shares with the fibre beside it, so a tear crosses a
section one voxel per frame -- it reads as a trickle running down the break
rather than a section giving way. With it a 4x4 column loses its whole
cross-section in one step, and the over-length cantilever snaps at the beam root
instead of the column base slowly crumbling.

**Failure is progressive, but a section at a time.** One step fails every voxel
over its limit; the survivors then carry what the dead were carrying, so the next
step fails whatever cannot hold that, and the structure comes apart over a few
frames. On `cantilever` that is 117 voxels a step over five steps, converging.

Taking only part of the overloaded set was tried and is worse in both ways that
matter. With the worst 5% band, `yard_cut` failed 3.6 voxels per solve over 68
solves: the tear crawled across the section a voxel at a time, which reads as a
slow wave, and each of those 68 frames paid a whole solve over the body. The
model has no timescale of its own -- nothing in it says how fast a crack should
run -- so a per-step cap is an arbitrary number that buys an artefact.

**A material has two limits.** `physical.strength` is what a voxel carries with
a load standing on it; `physical.strength * physical.toughness` is what it
carries with the load arriving all at once. Toughness is above 1 for anything
that gives before it breaks and below 1 for anything brittle:

| | toughness | standing | sudden |
|---|---|---|---|
| leaves | 60 | 16 | 960 |
| cloth | 40 | 32 | 1280 |
| rubber, grass | 25 | 320, 48 | 8000, 1200 |
| copper, plastic | 6 | 3600, 280 | 21600, 1680 |
| steel | 5 | 8000 | 40000 |
| wood | 3 | 480 | 1440 |
| dirt, sand | 2 | 40, 12 | 80, 24 |
| asphalt | 1.5 | 800 | 1200 |
| concrete, brick | 0.6 | 1600, 1000 | 960, 600 |
| stone, plaster | 0.5 | 2000, 400 | 1000, 200 |
| ice | 0.25 | 160 | 40 |
| glass | 0.2 | 240 | 48 |

Without it there is one column doing two jobs and they pull opposite ways.
Leaves have to be feeble standing -- a leaf holds up nothing -- and nearly
unbreakable falling, because a leaf hitting the ground is undamaged. On one
column, a felled tree at 25 gravities put 9,075 of its 10,030 voxels over the
limit and the canopy came apart into hundreds of fragments. On two it loses
1,466 leaf voxels and 94 wood ones: the tree sheds foliage and snaps a few
branches, which is what a tree hitting the ground does. Glass runs the other
way, and drops from 240 standing to 48 under a blow.

Toughness is what to reach for when a scene breaks too easily or not easily
enough on landing. It moves nothing about how the same material stands.

**A collision is the same solve with different inputs.** `World`'s impact phase
runs after the solve, reads `Contact.approach_velocity` -- the closing speed the
narrowphase sampled before gravity and before the solve -- and for any dynamic
body whose hardest contact beat `config.impact_gravities` runs the load solve
again with the voxels it landed on as the sinks and that speed, in multiples of
one step of gravity, as the load scale.

Use `approach_velocity` and not the post-solve `normal_impulse`: the impulse also
carries the resting load and the warm-start history, so a heavy body standing
still has a large one, and fracturing off it would crumble anything that merely
stands there. Approach velocity is near zero for a body at rest, which is why
scale 1 lands exactly on the self-weight case.

The threshold is 20 gravity-steps, about 3.3 m/s, or a 0.55 m drop. Measured on
the bench, that leaves `room`, `room_cut`, `tower`, `garden`, `pile` and
`overload` with no impacts at all; `mixed` records 21 impacts and zero failures,
which is the solve running on a dropped stack and correctly finding everything
inside what concrete and wood carry. `felled` and `cantilever` are the two that
break. Nothing in the table was tuned to get that.

An impact fails every overloaded voxel in one frame rather than one band of
them: the closing speed is gone by the next frame, so progressive erosion has
nothing to erode with, and a cap only means most of the impact is discarded.

Both solves judge a voxel on its load *less its own weight* -- what passes
through it to a neighbour. This matters only when the scale is large. A tree
landing at 25 gravities puts every one of its leaf voxels over leaves' strength
of 16 on self-weight alone, and judging on the total deleted 9,829 of the tree's
10,030 voxels: the canopy evaporated instead of coming apart. On the transmitted
load the same landing breaks the necks and the canopy leaves as several hundred
falling fragments, which is the difference between a body being erased and a body
being broken.

**Nothing restresses on its own.** A body is solved only when it is in the
collapse snapshot, which needs `Body.dirty` or `Body.overloaded`. A structure
that is overloaded but untouched never fails. Restressing every body every frame
is O(all solid voxels) per frame and would dominate the profile; continuous
settling is a separate change with its own measurement.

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
