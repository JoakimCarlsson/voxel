# Architecture

How the pieces fit together: the data model, the coordinate spaces and the frame.

This is the view that is not in any single module header, because it spans
several. Per-declaration detail — units, preconditions, complexity — lives in the
headers themselves; read them for the module you are changing.

## Engine and game

`engine/` is a Zig package with its own `build.zig`; the root depends on it by
path. `game` imports `voxel`; `voxel` cannot import `game`, because the engine
package does not declare it — a compile error, not a convention to remember.

`make engine-test` builds and tests the engine with no game in the graph at
all.

```
tools/bench.zig ──┐
                  ├──> game (scenes, entities, Player, Projectile, options, modes)
                  │       │
                  └───────┴──> voxel (the engine)
```

Layers inside the engine, each depending only downward — the arrangement Godot
and Unreal both use:

| Layer | Holds |
|---|---|
| `runtime` | the frame loop, which calls into a game |
| `entity` | entities, their handles, and their link to a body |
| `World` | bodies, frame phases, collapse, debris |
| `render`, `ui` | the renderer and the debug UI |
| `voxel`, `physics` | storage and simulation |
| `core` | handles, instrumentation, constants, vectors |
| `platform` | a window and an input source — not a renderer concern |

Two of those layers are seams rather than implementations. `platform` and
`render` each state an interface a backend satisfies, and `runtime` takes both
as comptime parameters, so a build picks one platform and one renderer and pays
nothing for the choice. See `platform/platform.zig` and `render/renderer.zig`;
`docs/rendering.md` covers what sits above and below the renderer line.

### Who owns the loop

The engine. `runtime.run` opens the platform and the renderer, owns the fixed
timestep and the profiling window, draws the overlay, and calls seven methods on
the game type it was handed:

```
setup(*Game, *World) !void                  once, before the first frame
input(*Game, *World, Frame) !void           once per frame, before stepping
cameras(*Game) []const view.Camera          once per frame, after input
update(*Game, *World, f32) !void            once per fixed step, before it
postStep(*Game, *World) !void               once per fixed step, after it
drawDebug(*Game, *World, *DebugDraw) void   once per frame, world space
drawUi(*Game, *canvas.Canvas) void          once per frame, window resolution
```

`run` is generic over the game type, so the hooks resolve at compile time and a
missing one is a compile error.

`input` runs at the frame rate and `update` at the simulation rate; entity update
belongs in the latter. `postStep` is where the bookkeeping a step forces goes --
a body destroyed by collapse and the entities that pointed at it. See
`docs/entities.md`.

A game must not run its own accumulator; the timestep belongs to the engine.

The game owns its cameras. `run` holds none: it asks for them each frame and
pairs each with the engine's own render settings and resolution. A game with one
camera returns a one-element slice, and a game with several returns several. The
`Frame` a game is given carries a `platform.Input` snapshot, not a window, so
nothing in the game names a platform type.

### Which side does a thing belong on

The test is whether a different game would want it.

| Engine | Game |
|---|---|
| `Camera.move` | which key calls it, and where a camera starts |
| `edit.fillBox` | the room it builds |
| the profiler overlay | the crosshair |
| `World.carveSphere` | the fire rate and the radius |
| the entity store | which entity kinds exist |

## The model

The scene is a set of **bodies**. Each body is a sparse voxel volume plus rigid
body state. There is no global grid and no global octree.

```
World                     owns the body registry and the chunk pool
 └─ Body                  voxel grid + transform + mass + physics state
     └─ Grid              chunk coordinate -> Chunk, hash map
         └─ Chunk         dim^3 voxels: materials, occupancy bitset, mip
```

Anything in the scene that is not a body is an **entity**, in a separate registry
joined to this one by `Body.Id`. See `docs/entities.md`.

A `Chunk` is `dim`-cubed (32) and holds three views of the same voxels:

| View | Answers | Granularity |
|---|---|---|
| `mat` | which material | 1 voxel |
| `rows` | is anything there | 32 voxels per word |
| `mip` | is anything there | 512 voxels per bit |

`mat` is only read when a material is actually needed. Connectivity, bounds
and collision all read `rows`; the raymarching shader reads `mip` to skip empty
space. Sparsity is which chunks exist, so a voxel write is a hash lookup plus an
array store and never restructures anything.

Chunks all have the same size, so they come from a shared `Chunk.Pool` free
list, and a chunk is returned the moment it empties.

## Coordinate spaces

Three, and mixing them is the most common source of bugs here.

| Space | Type | Meaning |
|---|---|---|
| voxel | `IVec3` | integer lattice, unbounded, signed |
| local | `Vec3` | metres, same axes and origin as voxel space |
| world | `Vec3` | metres, global |

```
world = rot * (local - com) + pos
```

`Body.pos` is the world position of the **centre of mass**, not the voxel
origin, because a rigid body rotates about its centre of mass. `com` is where
that point sits in local space.

Consequence: removing voxels moves `com`. `Body.recomputeMass` therefore also
shifts `pos` by the change, so the remaining voxels stay where they were. Skip
that and destruction teleports bodies.

Conversions: `Body.localToWorld`, `worldToLocal`, `voxelCenter`,
`voxelCenterWorld`, `worldToVoxel`, `dirToLocal`. Use them. `worldToVoxel`
floors rather than truncating, which is what makes negative coordinates correct.

`Chunk.chunkCoord` / `localCoord` / `chunkOrigin` split a world voxel
coordinate, and also floor correctly:
`chunkOrigin(chunkCoord(v)) + localCoord(v) == v` for all `v`.

## Derived data

Four things are derived from a body's voxels:

- mass, centre of mass, inertia tensor
- `surface`: voxels with at least one face exposed to air
- `bounds_cache`: the voxel-space bounding box
- each chunk's `mip`

All four are rebuilt by `Body.refresh`, which returns immediately unless
`dirty` is set. Anything that edits voxels must set `dirty`; `World.step`
refreshes every dirty body in phase 2.

`surface` matters for cost: interior voxels can be neither seen nor touched, so
contact generation only ever iterates the surface.

## Worlds do not move

A body's grid holds a pointer to `World.pool`, so a `World` that already holds a
body cannot be copied or moved: the copy's bodies point into the original. Build
one in place and pass it by pointer. A test helper that returned a populated
world by value survived only on the compiler eliding the copy, and started
looping forever the day a field was added to `World`.

## Handles, not pointers

`Body.Id` is a 24-bit slot index plus an 8-bit generation. Removing a body bumps
its slot generation, so every existing handle to it stops resolving and
`World.get` returns null instead of the slot's next occupant.

This exists because collapse destroys and creates bodies *inside* a frame. A
`*Body` captured before `World.step` may dangle after it. The solver relies on
this: a contact whose second body was destroyed mid-frame resolves to null and
is skipped rather than following a dangling pointer.

## The frame

`World.step` runs these phases in order. They do not interleave.

1. **Kinematic.** Advance every `.kinematic` body from its own `vel` and
   `omega`. First, so every later phase sees this frame's pose. See
   `docs/physics.md` on body kinds.
2. **Collapse.** Snapshot the dirty bodies, then solve each one's load and
   relabel it. The load solve fails the most overloaded voxels and removes them;
   the labelling that follows sees the holes like any other. Components still
   touching an anchor stay; others become new dynamic bodies, are deleted as
   dust below their material's `fracture.min_fragment_voxels`, or are refused
   for budget. The snapshot is taken first so a fragment born this frame is not
   relabelled until the next.
3. **Refresh.** Rebuild derived data for dirty bodies.
4. **Index.** Rebuild `World.bvh`, the bounding volume hierarchy over every
   body's world box. Here because refresh has just made every box current and
   contacts is the first phase that reads one.
5. **Contacts.** Broadphase against the tree, then voxel-level narrowphase.
6. **Islands.** Partition the contacts into groups that share no dynamic body.
7. **Solve.** Substepped contact solve per island, then sleep bookkeeping.
8. **Capture.** Store contact impulses for the next frame's warm start.
9. **Impact.** Fracture every dynamic body a collision overloaded, from the
   closing speeds the narrowphase sampled and the contact list the solve just
   wrote. Here because it needs the solved frame, and before debris because
   debris decides what may sleep.
10. **Debris.** Record what held each awake body up, merge adjacent sleeping
   rubble into one body, then convert long-settled sleepers back into static
   geometry. Second to last, because both steps read what the solve decided and
   both destroy or convert bodies.
11. **Sensors.** List what overlaps each `.sensor` body into
   `World.sensor_events`. Last, so every handle in the list still resolves when
   the caller reads it.

Determinism follows from the ordering: same inputs, same outputs, which is what
makes a misbehaving collapse debuggable at all.

Phase boundaries are the seam for parallelism. Within a phase, work either reads
shared state or writes to storage private to the worker; across phases there is
one barrier. `World.useThreads` turns that on for two phases:

- **Contacts** splits the first bodies across tasks by surface-voxel count, each
  task filling its own list, concatenated in slot order afterwards.
- **Solve** gives each task whole islands. Two islands share no body the solver
  writes to, so nothing is coordinated inside the phase.

Both partition their output and merge it in a fixed order, so a threaded frame
produces the same numbers as a single-threaded one, bit for bit. Worker count is
a performance knob and nothing else, which is what `World`'s "threading the
frame changes no result" test pins.

Neither fans out unconditionally: a task has to be given enough work to pay for
starting it, and below the thresholds in `contacts` and `solver` the phase runs
on the calling thread.

## Collapse in detail

`connectivity.label` partitions a grid into 6-connected components and marks
each anchored or not, via a predicate. 6-connected is deliberate: voxels meeting
only at a corner are not connected, so a wall hanging off one diagonal contact
falls.

`World.collapse` then decides:

| Components | Outcome |
|---|---|
| 0 | body destroyed |
| 1, unanchored, static, not settled | promoted to dynamic in place |
| 1, otherwise | nothing |
| many, some anchored | largest anchored keeps the body and handle; others split off |
| many, none anchored | largest keeps the body and handle and is promoted with them |

The two promotions are the same rule seen twice, and both skip a body whose
`Body.settled` is set -- see "Debris" below. The many-component case promotes
*within the same pass* rather than leaving it to the next frame's relabel:
`refresh` clears `dirty` at the end of this frame, so there is no next relabel
to leave it to.

A new fragment inherits the parent's orientation *and voxel coordinates*, so
nothing has to be rebased; `recomputeMass` shifts its origin so the voxels do
not move. Its velocity is the parent's velocity at the fragment's new centre of
mass, so the split neither teleports nor accelerates anything.

Anchoring is `Body.anchor_below`: voxels at or below that local height hold the
body up. It defaults to "anchors nothing", so an unpinned body falls as soon as
it is relabelled.

## The stress model

Before it labels anything, collapse runs `voxel/stress.zig` over the body. That
is the step that makes a structure fail by *load* rather than only by
disconnection: shoot out the bottom of a wall on this engine and the remainder
starts shedding its most loaded voxels instead of hanging by whatever still
touches the ground.

Every solid voxel starts carrying one voxel-weight of its own material -- the
unit `material.physical.strength` is already stated in, so nothing converts.
Voxels at or below `Body.anchor_below` are sinks. Each voxel's 6-connected graph
distance to the nearest anchor comes from one breadth-first search; the voxels
are then walked in *descending* distance, each pushing its accumulated load onto
its strictly nearer neighbours, split evenly. Descending distance makes the flow
acyclic, so one pass is exact: no relaxation, no convergence question, and a
deterministic answer with no tie-breaking. Both halves are O(solid voxels),
the same order as the `connectivity.label` already running in this phase.

Before a band is poured onto the one below it, the band is **levelled**:
neighbours the same distance from an anchor even their load out over
`config.stress_share_passes` rounds of a conservative exchange. Without it every
path to an anchor carries its own column alone, and a tear walks across a section
one voxel at a time -- a wall unzipping fibre by fibre rather than a section
giving way. Levelling is what makes a cross-section carry together and therefore
fail together.

`flood` records each voxel's solid neighbours as it discovers them and
`classify` sorts them into nearer and equal, so the levelling rounds and the
pour are array reads. The solve costs about twice `connectivity.label` over the
same body, and both are walked once per collapse of it.

A voxel over its material's strength has failed, and one pass takes all of them.
That is still progressive: the survivors pick up what the dead were carrying, so
the next frame fails whatever cannot hold the redistributed load, and a structure
comes apart over several frames. Taking a *fraction* of the overloaded set
instead -- the worst few, or a band around the worst -- is what makes a tear
crawl across a section one voxel per frame, which reads as a slow wave and pays
a whole solve for every voxel it takes. `docs/physics.md` has
the model, its limits, and how the strength table is calibrated against it.

Only a `.static` body is stressed here, because `anchor_below` is what this
model treats as support and a dynamic body is held by contacts instead. What
happens to a *dynamic* body is the impact phase, below.

Two flags carry the pass across frames. `Body.dirty` is what puts a body into
the collapse snapshot at all, and `refresh` clears it later in the same frame --
so a body that shed voxels would never be looked at again. `Body.overloaded` is
what survives that: the snapshot takes a body with either flag set.

## Debris

Collapse decides what comes apart. The debris phase decides what happens to the
pieces afterwards, so that a player who keeps shooting does not accumulate
dynamic bodies without bound.

**Settling.** A dynamic body that is asleep, has stayed asleep for
`config.settle_time` on top of `config.sleep_time`, and was held up only by
static geometry or the ground plane becomes static again. It then leaves the
constraint graph entirely: no island, no solve, no contacts of its own.

"Held up by" is decided from the contact normals, and only from contacts steep
enough to be carrying weight -- a block with a loose block resting on top of it
is still resting on the ground. The verdict is recorded on the body while it is
still awake, in `Body.rests_on_static`, because contact generation skips a
sleeping body and the answer is gone by the time it is needed.

A body resting on another *dynamic* body never settles: the thing under it can
still move. When that thing settles, the sleepers above it are woken to earn a
fresh verdict, so a heap settles upwards a layer at a time.

**The trap.** A settled body is static and, by default, anchored to nothing, so
the collapse rule above would promote it straight back to dynamic on the next
relabel and the conversion would look like a no-op. `Body.settled` is what stops
that. `Body.wake` clears it and `World.carveSphere` wakes everything it touches,
so shooting settled debris puts it back on the ordinary collapse path with no
special case.

**Merging.** Several small, sleeping, adjacent bodies become one. The largest
member keeps the body and its handle; the others are absorbed and destroyed
through `World.removeBody`. "Small" is per material, `fracture.max_rubble_voxels`,
resolved the way the dust threshold is.

Unlike a split, a merge is not free. A fragment inherits its parent's voxel
coordinates, so two fragments from different parents have unrelated lattices and
unrelated orientations: the absorbed body's voxels are resampled into the
target's lattice through `Body.worldToVoxel`, which floors. A merged body is
therefore a voxel-scale *approximation* of the union of its inputs, not an exact
one, and the largest member is the target specifically to minimise how much gets
resampled.

A merge only happens where the resampled voxels are actually connected to the
target's. Merging a disconnected pair would produce a body collapse splits
straight back apart on the next frame, which is a loop rather than a merge.

Momentum is conserved across a merge -- combined linear momentum over the
recomputed mass, combined angular momentum about the new centre of mass. Every
input is asleep, so both are zero in practice.

## Impact

The standing solve answers "can this hold itself up". It says nothing about a
body that is already falling, so a felled tree used to land intact. The impact
phase is the other half, and it is the same solve with two inputs changed.

After the solve, every manifold point carries the closing speed the narrowphase
sampled for it *before* gravity and before the solve -- the frame's collision
energy, with none of the resting load in it. A body whose hardest contact closed
faster than `config.impact_gravities` times the speed gravity adds in one step
counts as having hit something.

For such a body the load solve runs again with:

- **the voxels it landed on as the sinks**, taken from the contact points, since
  those are what is arresting it;
- **the closing speed as the load scale**, in the same multiples of one step of
  gravity.

The units come out right on their own. A body at rest closes at about one step
of gravity per step, so it would be solved at scale 1 -- which is exactly the
self-weight case a standing structure already passes. There is no second
threshold to calibrate and no new material property: `strength` is the same
column, in the same units.

What that buys is shape-dependence. A tree landing flat spreads over many
contacts, every path to a sink is short, and it survives. The same tree landing
on one branch tip funnels its whole mass through that branch and snaps it. The
voxels that fail are removed, `Body.dirty` and `Body.overloaded` are set, and the
next frame's collapse splits the body along the holes exactly as it would after a
bullet.

Both solves fail everything over the limit in one frame. For an impact there is
no alternative: the closing speed is gone by the next frame, so there is nothing
left to erode with and a cap would just mean the impact was mostly ignored.

A voxel is judged against `physical.strength * physical.toughness` here, not
against `strength` alone: a material has one limit for a load standing on it and
another for a load arriving at once, and for leaves the two differ by sixty
times. See `docs/physics.md` for the table.

A voxel is judged on what passes *through* it -- its accumulated load less its
own weight -- rather than on the load including itself. Carrying only itself
never destroys a voxel however hard the body is loaded, so the outermost leaf on
a branch is not deleted by its own inertia; what fails is the neck it hangs from,
and the leaf comes away as a fragment. Judging on the total instead erased 98% of
a landing tree's voxels rather than breaking it into pieces.

Static geometry does not fracture on impact. The body being arrested is the
dynamic one; a floor taking a crater from what lands on it is not built.

## Budgets

`config.budget` capacities are allocated in `World.init` and never grown. Hitting
one is a design decision, not an error: the code picks a behaviour and records it
in `World.Stats`, so a truncation appears in the profile rather than silently
looking like success.

This is why the solver and contact generation neither allocate nor return
errors. `World.step` still returns an error union because collapse allocates.

## What is not here

- No deformation. "Sag" here is progressive failure -- the weakest voxels go
  first and the load redistributes -- not bending. Bodies are rigid and voxels
  sit on a lattice; a grid that deforms is a different engine.
- No bending moment and no lateral load spreading in the stress model. Load
  takes the shortest path to an anchor, so voxels the same distance from one
  never load each other. It is a load path, not a stiffness solve.
- No spontaneous settling. A body is only restressed when something marked it
  dirty or the last pass took voxels off it, so a structure that is overloaded
  but untouched will never fail on its own. Restressing every body every frame
  is O(all solid voxels) per frame and would dominate the profile.
- No impact damage to static geometry. A body that lands hard fractures itself;
  what it landed on is untouched, so there are no craters from falling debris.
- No fatigue. Each impact is judged on its own closing speed, so a body is no
  weaker for having been dropped ten times already.
- No exact merge. Rubble merging resamples through the target's lattice and is
  a voxel-scale approximation; a merge that preserved both inputs exactly would
  need a body to hold more than one lattice.
- No index of anything below a body. `physics/Bvh.zig` indexes body boxes for
  the broadphase, the queries and the shader; inside a body the traversal is
  still the mip-skipping DDA over the voxel lattice.
- No incremental refit. The tree is rebuilt whole every frame and again on the
  first query after the world changed; see `docs/profiling.md` for the cost.
- No parallel collapse. Labelling is per body and would fan out, but the phase
  allocates per component and edits the body map, so the seam is labelling
  first and applying afterwards, which is a change to collapse rather than to
  the frame.
- No parallel solve *within* an island. A pile in one heap is one island, which
  is exactly the case that costs the most.
