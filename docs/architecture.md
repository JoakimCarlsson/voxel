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
                  ├──> game (scenes, Player, options, modes)
                  │       │
                  └───────┴──> voxel (the engine)
```

Layers inside the engine, each depending only downward — the arrangement Godot
and Unreal both use:

| Layer | Holds |
|---|---|
| `runtime` | the frame loop, which calls into a game |
| `World` | bodies, frame phases, collapse |
| `render`, `ui`, `mesh`, `io` | the renderer, the debug UI, meshing, file writers |
| `voxel`, `physics` | storage and simulation |
| `core`, `config`, `math` | handles, instrumentation, constants, vectors |
| `platform` | the Win32 window — not a renderer concern |

### Who owns the loop

The engine. `runtime.run` opens the window and the device, owns the fixed
timestep and the profiling window, draws the overlay, and calls three methods on
the game type it was handed:

```
setup(*Game, *World) !void                       once, before the first frame
input(*Game, *World, *view.Camera, Frame) !void  once per frame, before stepping
drawUi(*Game, *canvas.Canvas) void               once per frame, window resolution
```

`run` is generic over the game type, so the hooks resolve at compile time and a
missing one is a compile error.

A game must not run its own accumulator; see `docs/decisions.md` for the
timestep and why it belongs to the engine.

### Which side does a thing belong on

The test is whether a different game would want it.

| Engine | Game |
|---|---|
| `Camera.move` | which key calls it |
| `edit.fillBox` | the room it builds |
| the profiler overlay | the crosshair |
| `World.carveSphere` | the fire rate and the radius |

## The model

The scene is a set of **bodies**. Each body is a sparse voxel volume plus rigid
body state. There is no global grid and no global octree.

```
World                     owns the body registry and the chunk pool
 └─ Body                  voxel grid + transform + mass + physics state
     └─ Grid              chunk coordinate -> Chunk, hash map
         └─ Chunk         dim^3 voxels: materials, occupancy bitset, mip
```

A `Chunk` is `dim`-cubed (32) and holds three views of the same voxels:

| View | Answers | Granularity |
|---|---|---|
| `mat` | which material | 1 voxel |
| `rows` | is anything there | 32 voxels per word |
| `mip` | is anything there | 512 voxels per bit |

`mat` is only read when a material is actually needed. Connectivity, meshing,
bounds and collision all read `rows`; the raymarching shader reads `mip` to skip empty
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
contact generation and meshing only ever iterate the surface.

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

1. **Collapse.** Snapshot the dirty bodies, then relabel each one. Components
   still touching an anchor stay; others become new dynamic bodies, are deleted
   as dust below their material's `fracture.min_fragment_voxels`, or are refused
   for budget. The snapshot is taken first so a fragment born this frame is not
   relabelled until the next.
2. **Refresh.** Rebuild derived data for dirty bodies.
3. **Contacts.** Broadphase over body pairs, then voxel-level narrowphase.
4. **Islands.** Partition the contacts into groups that share no dynamic body.
5. **Solve.** Substepped contact solve per island, then sleep bookkeeping.
6. **Capture.** Store contact impulses for the next frame's warm start.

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
on the calling thread. See `docs/decisions.md` for what that costs when it is
skipped.

## Collapse in detail

`connectivity.label` partitions a grid into 6-connected components and marks
each anchored or not, via a predicate. 6-connected is deliberate: voxels meeting
only at a corner are not connected, so a wall hanging off one diagonal contact
falls.

`World.collapse` then decides:

| Components | Outcome |
|---|---|
| 0 | body destroyed |
| 1, unanchored, static | promoted to dynamic in place |
| 1, otherwise | nothing |
| many | largest anchored keeps the body and handle; others split off |

A new fragment inherits the parent's orientation *and voxel coordinates*, so
nothing has to be rebased; `recomputeMass` shifts its origin so the voxels do
not move. Its velocity is the parent's velocity at the fragment's new centre of
mass, so the split neither teleports nor accelerates anything.

Anchoring is `Body.anchor_below`: voxels at or below that local height hold the
body up. It defaults to "anchors nothing", so an unpinned body falls as soon as
it is relabelled.

## Budgets

`config.budget` capacities are allocated in `World.init` and never grown. Hitting
one is a design decision, not an error: the code picks a behaviour and records it
in `World.Stats`, so a truncation appears in the profile rather than silently
looking like success.

This is why the solver and contact generation neither allocate nor return
errors. `World.step` still returns an error union because collapse allocates.

## What is not here

- No stress model. Structures stand until disconnected, rather than sagging
  first. This is the intended differentiator and has no reference
  implementation to copy.
- No spatial index over bodies. Broadphase and ray tests are both linear in
  body count; see `docs/profiling.md` for what that costs.
- No parallel collapse. Labelling is per body and would fan out, but the phase
  allocates per component and edits the body map, so the seam is labelling
  first and applying afterwards, which is a change to collapse rather than to
  the frame.
- No parallel solve *within* an island. A pile in one heap is one island, which
  is exactly the case that costs the most; see `docs/decisions.md`.
