# voxel-destruction

A voxel destruction engine in Zig 0.16. Everything is voxels, everything can be
broken, and what is left has to hold itself up or fall.

No dependencies: no GLFW, no SDL, no Vulkan SDK.

```
zig build run       # window: shoot the room
zig build test      # 244 tests
zig build bench     # profiling scenes
```

`-Doptimize` defaults to `ReleaseFast`; pass `-Doptimize=Debug` to debug.

## Controls

`WASD` move, mouse (hold left) or arrows look, `space`/`ctrl` up/down, `shift`
faster, `F` or right-click shoot, `F1` overlay, `P` pause, `Esc` quit.

## Two resolutions

- The **window** is whatever size you make it.
- The **render target** is the window divided by a scale factor, default 2. The
  scene is raymarched at that size and upscaled.

Render resolution dominates cost: 1080p is 16x the pixels of 480x270. The
overlay shows both and cycles the scale from 1/1 to 1/4, so the tradeoff is made
while watching the frame time it affects. `--native` starts at full resolution.

The overlay draws at *window* resolution, not into the render target. Drawn into
the target it is magnified with the scene: at 480x270 in an 1780-wide window
every UI pixel becomes nearly four, which made a compact panel fill half the
screen.

## Profiling

`zig build bench` runs deterministic scenes and reports zones, counters, and
**derived ratios**. Read the derived block first: a total says where time went,
a ratio says why, and each carries a hint about what a bad value means.

```
zig build bench -- --json          # one object per scene, diffable
zig build bench -- --scene pile    # one scene
zig build bench -- --threads 1     # pin the render bands
```

Key metrics: `dda_steps_per_ray` (rays crawling empty space),
`ns_per_ray` (per-ray setup), `grid_rows_scanned_per_ray` (must be 0 -- anything
else is a full grid scan in a hot loop), `aabb_tests_per_ray` (wants a spatial
index), `warm_start_hit_rate` (low means the contact set is flickering),
`awake_fraction` (should fall to 0 as a scene settles).

Fine per-voxel counters are compiled out by default; `zig build bench` enables
them, or `-Dprofile=true` for the demo.

Measured, all cores, both levels of empty-space skipping:

| scene | 1920x1080 | 960x540 |
|---|---|---|
| `room` | 13.6 ms / 73 fps | |
| `room_close` | 17.5 ms / 57 fps | |
| `room_inside` | 51.4 ms / 19 fps | 11.4 ms / 88 fps |
| `pile` | 227 ms / 4 fps | 59.6 ms / 17 fps |

Render threading scaled 5.6x from 1 band to 16 on this machine.

## Layout

```
src/
  config.zig          constants and budgets, all preallocated
  math.zig            Vec3, IVec3, Quat, Mat3
  core/handle.zig     generational handles and slot map
  core/profile.zig    zones, counters, derived ratios
  voxel/              Chunk, Grid, Body, material, edit, connectivity
  physics/            contacts (voxel vs voxel), solver (TGS Soft)
  mesh/greedy.zig     binary greedy meshing
  render/raymarch.zig two-level DDA, banded across threads
  render/window.zig   Win32 window, client-resolution compositing
  ui/                 canvas, 5x7 font, immediate-mode widgets, overlay
  io/                 OBJ and PNG writers
  World.zig           bodies, frame phases, collapse
  bench.zig           benchmark scenes
```

## Architecture

- Scene is a set of voxel **bodies**, each a sparse-chunked dense grid with its
  own transform. No global octree; sparsity is which chunks exist.
- All chunks are the same size, so they come from a `MemoryPool` free list.
- Bodies are addressed by **generational handle**, never pointer: collapse
  deletes and creates bodies mid-frame.
- Every frame-loop budget is preallocated in `World.init`, so the frame loop
  neither allocates nor returns errors. Running out of fragments is a design
  decision surfaced as a counter, not `error.OutOfMemory`.
- The **occupancy bitset is the primary structure**, not a cache. Each chunk
  also keeps a 64-bit mip summary, one bit per 8-cubed block, so a ray can skip
  empty space *inside* an occupied chunk -- where a hollow building's air lives.
- Collision is **voxel against voxel**: no GJK, no EPA, no hull generation. A
  fragment that broke off two milliseconds ago needs no shape conversion.
- The solver **substeps** rather than iterating (TGS Soft), with warm starting
  and a relax pass.
- The frame is a sequence of **phases with barriers**, which is the seam
  parallelism goes in at.

## Not built yet

- **The stress model**: load propagation against per-material limits, so a
  building sags before it goes instead of standing until disconnected. This is
  the differentiator and has no reference implementation to copy.
- **A spatial index for rays.** `pile` shows 73 AABB tests per ray. Biggest win
  available.
- **GPU rendering.** The CPU raymarcher's traversal is the same one a compute
  shader needs, so it becomes the reference to check the shader against.
- **Threading the simulation.** Render is banded; world phases are not.
- **Debris management** beyond the dust threshold: merging small fragments into
  one rubble body, returning settled debris to static geometry.
- Multiple materials with distinct fracture behaviour, fire, water.
