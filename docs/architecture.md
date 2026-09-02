# Architecture

How the pieces fit together: the data model, the coordinate spaces and the frame.

This is the view that is not in any single module header, because it spans
several. Per-declaration detail — units, preconditions, complexity — lives in the
headers themselves; read them for the module you are changing.

## Engine, runtime and game

One Zig package, one `build.zig` at the repository root. Three products sit
above the engine facade:

```
game (scenes, entities, Player, options, modes)
  │
runtime (window, renderer, frame loop; main.zig lives here)
  │
  └──> engine/engine.zig   the facade: the single door into the engine
```

`make engine-test` builds and tests the engine with no product in the graph.

Inside the engine, every layer is a **registered module** whose `.imports` list
in `build.zig` is the rule. A module absent from another's list cannot be
imported from it:

| Layer | Module | May import |
|---|---|---|
| L8 | `renderer` | core, platform, gpu, voxel, physics, simulation |
| L7 | `scene` | core, assets, voxel, physics, simulation |
| L6 | `simulation` | core, jobs, voxel, geometry, physics, destruction |
| L5 | `destruction` | core, jobs, voxel, geometry, physics |
| L4 | `physics` | core, jobs, voxel, geometry |
| L3 | `geometry` | core, jobs, voxel |
| L2 | `voxel`, `gpu`, `assets` | core and, for `assets`, voxel |
| L1 | `platform`, `jobs` | core |
| L0 | `core` | the standard library |

Adding an edge is an architectural change and goes in the commit message. A
directory is entered only through its `name.zig`; there is no reaching into
another module's files.

Two layers are seams rather than implementations. `platform` and `renderer` each
state an interface a backend satisfies, and `runtime` takes both as comptime
parameters, so a build picks one platform and one renderer and pays nothing for
the choice. See `platform/platform.zig` and `renderer/renderer.zig`;
`docs/rendering.md` covers what sits above and below the renderer line.

### Who owns the loop

The engine. `runtime.run` opens the platform and the renderer, owns the fixed
timestep and the profiling window, draws the overlay, and calls six methods on
the game type it was handed. `runtime.runScene` uses the same loop with
`SceneWorld(Payload)` as the root:

```
setup(*Game, *WorldRoot) !void              once, before the first frame
input(*Game, *WorldRoot, Frame) !void       once per frame, before stepping
cameras(*Game) []const view.Camera          once per frame, after input
update(*Game, *WorldRoot, f32) !void        once per fixed step, before it
postStep(*Game, *WorldRoot) !void           once per fixed step, after it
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
simulation.World          the frame: phase order, workers, stats
 ├─ physics.World         bodies, contacts, manifolds, islands, the BVH
 │   └─ Body              transform + velocity + mass + a voxel region
 │       └─ Grid          chunk coordinate -> Chunk, hash map
 │           └─ Chunk     dim^3 voxels: materials, occupancy bitset, mip
 └─ destruction.Scratch   what the fracture and debris phases reuse
```

`Body` keeps its derived data but not the algorithms that produce it: mass,
centre of mass and inertia come from `physics/mass/`, and the surface-voxel list
from `geometry/surface.zig`.

Authored scene identity lives above the body registry. `scene.SceneWorld`
stores objects and prefab instances, then links them to one or more bodies by
`Body.Id`. Binary prefab and level documents live in `assets/`, and loading
those documents does not create bodies until the scene layer instantiates them.
See `docs/entities.md`.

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
2. **Collapse.** Snapshot the dirty bodies, then, for each: shed whatever its
   materials can no longer carry at that distance from support
   (`destruction/cohesion.zig`), then relabel. Components still touching an
   anchor stay; others become new dynamic bodies, are deleted as dust below
   their material's `fracture.min_fragment_voxels`, or are refused for budget.
   The snapshot is taken first so a fragment born this frame is not relabelled
   until the next.
3. **Refresh.** Rebuild derived data for dirty bodies.
4. **Index.** Rebuild `World.bvh`, the bounding volume hierarchy over every
   body's world box. Here because refresh has just made every box current and
   contacts is the first phase that reads one.
5. **Contacts.** Broadphase against the tree, then voxel-level narrowphase.
6. **Islands.** Partition the contacts into groups that share no dynamic body.
7. **Solve.** Substepped contact solve per island, then sleep bookkeeping.
8. **Capture.** Store contact impulses for the next frame's warm start.
9. **Impact.** Break the material at every contact whose impulse exceeded what
   that voxel can carry, and throw what comes off as rubble bodies. Here because
   the impulses are only final after the solve, and before debris because a
   damaged body is woken and a woken body is neither merged nor settled. See
   `docs/physics.md`.
10. **Debris.** Record what held each awake body up, merge adjacent sleeping
   rubble into one body, then convert long-settled sleepers back into static
   geometry. Late, because every step of it reads what the solve decided and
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

## Debris

Collapse decides what comes apart. The debris phase decides what happens to the
pieces afterwards, so that repeated destruction does not accumulate dynamic
bodies without bound.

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
so carving settled debris puts it back on the ordinary collapse path with no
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

## Material cohesion

Connectivity is topological: a voxel is attached if it shares a face with an
attached one, whatever either is made of. That alone lets one thread of cloth
hold up a concrete wall. `material.cohesion.span` is each material's answer to
"and for how far", in voxels, and `destruction/cohesion.zig` applies it at the
top of the collapse phase in two walks:

1. The **core** is what holds itself up: anchored voxels, plus every
   unlimited-span voxel reachable from one without leaving unlimited-span or
   anchored voxels. A stone tower on a lawn is core all the way up, so the grass
   beneath it limits nothing -- getting that wrong is what made a first version
   shed the roof of the demo house.
2. Everything else is measured outwards from the core a step at a time. A voxel
   first reached at step `d` is shed when `d` passes its own material's span, and
   a shed voxel carries nothing further.

Only what the walk reaches is shed. Whatever lay beyond the first shed voxel is
left alone, and the relabel immediately after finds it cut off and drops it as
one fragment -- so a leafy branch end falls as a branch end instead of dissolving
into single voxels. The same property is what keeps a severed crown whole: it is
no longer reachable from the anchor, so the walk never enters it.

A body with no anchored voxel sheds nothing. Everything in free fall is already
falling as one piece, and a fragment that just came loose must not dissolve.

Spans are set well above the scale of the geometry built from each material, so
adding this changed no existing scene except the tree, whose canopy had to gain a
twig skeleton: 20% of it was more than `leaves`' span from the nearest wood.
`scenes`' "every leaf is close enough to wood" test is what keeps the skeleton
and the span in step.

## Budgets

`config.budget` capacities are allocated in `World.init` and never grown. Hitting
one is a design decision, not an error: the code picks a behaviour and records it
in `core.Stats`, so a truncation appears in the profile rather than silently
looking like success.

This is why the solver and contact generation neither allocate nor return
errors. `World.step` still returns an error union because collapse allocates.

## What is not here

- No stress model. Structures stand until disconnected, rather than sagging
  first. This is the intended differentiator and has no reference
  implementation to copy. Two things get part of the way and neither is it:
  the impact phase breaks material a *collision* overloaded, and is
  deliberately blind to a load that is merely resting, so a tower left leaning
  on a house stays there instead of crushing it; and `destruction/cohesion.zig`
  gives each material a distance it can carry itself, which is what makes
  foliage tear off a cut branch, but knows nothing of what anything weighs. A
  steel beam hanging on a single leaf still hangs there.
- No exact merge. Rubble merging resamples through the target's lattice and is
  a voxel-scale approximation; a merge that preserved both inputs exactly would
  need a body to hold more than one lattice.
- No index of anything below a body. `physics/collision/broadphase/bvh.zig` indexes body boxes for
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
