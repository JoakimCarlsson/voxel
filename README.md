# voxel-destruction

A voxel destruction engine in Zig 0.16. Everything is voxels, everything can be
broken, and what is left has to hold itself up or fall.

Rendering is a Vulkan compute shader. No GLFW, no SDL, no generated bindings:
the window is raw Win32 and `vulkan-1` is loaded at run time from ~70
hand-written declarations. The only external tool is `glslc`, from the Vulkan
SDK, to compile the two shaders.

```
make run          # window: walk the scene
make bench        # what it costs, and how much of it fits, headless
make test         # the test suite, plain and instrumented
make engine-test  # the engine on its own, headless: no window, no driver
make help         # every target
```

`-Doptimize` defaults to `ReleaseFast`; pass `-Doptimize=Debug` to debug.

`glslc` is found through `VULKAN_SDK`, the versioned directories under
`<drive>\VulkanSDK`, or `PATH` -- so a normal SDK install needs no setup, even
in the shell it was installed from. `-Dglslc=<path>` overrides the search.

## Controls

`WASD` move, mouse (hold left) or arrows look, `space`/`ctrl` up/down, `shift`
faster, `F` or right-click shoot, `G` launch a grenade, `C` switch camera, `F1`
overlay, `P` pause, `Esc` quit.

## Two resolutions

- The **window** is whatever size you make it.
- The **render target** is the window divided by a scale factor, default 2. The
  scene is raymarched at that size and upscaled by a compositing shader.

Render resolution dominates render cost: 1080p is 16x the pixels of 480x270.
The overlay shows both and cycles the scale from 1/1 to 1/4, so the tradeoff is
made while watching the frame time it affects. `--native` starts at full
resolution -- which the GPU is comfortable with, unlike its predecessor.

The debug UI draws at *window* resolution, into a separate layer the compositor
blends over the upscaled scene. Drawn into the render target it would be
magnified with the scene: at 480x270 in an 1780-wide window every UI pixel
becomes nearly four, which made a compact panel fill half the screen.

Its pixel scale follows the window height — 1 at 720p, 2 at 1080p, 3 at 1440p,
4 at 4K — and the overlay panel sizes itself to whatever it currently contains,
backing the scale off if that would not fit. Collapsing a section shrinks it;
rows that still do not fit are named in the title rather than clipped away in
silence.

## Profiling

The engine instruments itself: zones, counters, and **derived ratios**. Read the
derived block first: a total says where time went, a ratio says why, and each
carries a hint about what a bad value means. The `F1` overlay shows the last
completed window live, and `docs/profiling.md` describes every metric.

Key metrics: `gpu_render_ms` (device time in the render passes),
`dda_steps_per_ray` (rays crawling empty space), `ns_per_ray` (per-ray setup),
`aabb_tests_per_ray` (wants a spatial index), `warm_start_hit_rate` (low means
the contact set is flickering), `awake_fraction` (should fall to 0 as a scene
settles).

The ray counters are tallied by the shader itself and read back a frame later.
They are compiled out by default -- both the Zig side and the shader's atomics;
`-Dprofile=true` compiles them in.

`make bench` runs the same instrumentation over fixed scenes with no window, so
a change needs no play session to measure. It reports a per-frame distribution
rather than an average -- read p95, not the mean -- and sweeps each axis until
the frame budget breaks, which is the answer to how many voxels, bodies or
contacts fit at once. `make bench-check` compares a run against a recorded
baseline and exits non-zero on a regression. See `docs/profiling.md`.

## Layout

The engine is a Zig package with its own `build.zig`, and the game depends on it
by path. The game imports the engine; the engine cannot import the game, because
the engine package does not declare it — a compile error, not a convention.

```
engine/                package "voxel", builds and tests on its own
  build.zig
  build.zig.zon
  src/
    core/constants.zig      constants and budgets, all preallocated
    core/math/math.zig        Vec3, IVec3, Quat, Mat3
    core/containers/containers.zig      generational handles and slot map
    core/profile/profile.zig     zones, counters, derived ratios
    voxel/               Chunk, Grid, Body, material, edit, connectivity
    core/math/ray.zig      a ray and a box: the geometry everything above shares
    physics/shapes.zig   query shapes and volumes, against a body's lattice
    voxel/queries/dda.zig      the mip-skipping lattice walk, the CPU half of the shader
    physics/collision/broadphase/  the BVH over body boxes, and the pairs it offers
    physics/collision/narrowphase/ voxel against voxel: this frame's contacts
    physics/collision/manifold/    coalescing them per plane, and the warm-start cache
    physics/dynamics/island.zig   partitioning the manifold points into solvable sets
    physics/solver/      substepped sequential impulses (TGS Soft)
    physics/world/       raycast, sweep and overlap
    renderer/renderer.zig  the renderer seam: what is above the line and below
    gpu/vk.zig        hand-written Vulkan declarations, loaded at run time
    renderer/render_world.zig     the world flattened into buffers a shader can walk
    gpu/device.zig    loader, instance, surface, device, memory, barriers
    renderer/vulkan/swapchain.zig presentation and the blit onto the acquired image
    gpu/staging.zig   the upload arena device-local buffers are copied from
    renderer/vulkan/pipelines.zig descriptor layouts, sets, the two compute pipelines
    renderer/vulkan/passes.zig    recording the raymarch and composite dispatches
    renderer/debug/counters.zig  the device counters and timestamps that travel back
    renderer/debug/offscreen.zig device image to CPU pixels, and image comparison
    renderer/vulkan/backend.zig       the frame: uploads, images, submission, presentation
    renderer/vulkan/null.zig      the null renderer: accepts submissions, discards them
    renderer/debug/layer.zig     premultiplied UI layer the compositor blends
    renderer/camera.zig      cameras, render settings, and the view pairing them
    shaders/      raymarch.comp (two-level DDA), composite.comp
    platform/platform.zig the platform seam: window and input interface
    platform/backends/windows.zig  Win32 window and input
    platform/backends/headless.zig no window, no input, a fixed surface size
    ui/                  canvas, 5x7 font, immediate-mode widgets, overlay
    simulation/world.zig        the body registry and the storage a frame works on
    simulation/pipeline.zig         the eleven phases and the order they run in
    destruction/fracture.zig     relabelling a dirty body and splitting off what falls
    destruction/          support, merging rubble, settling it back to static
    sim/kinematic.zig    code-driven bodies; sim/sensors.zig  overlap reporting
    physics/world/broadphase_index.zig        keeping the broadphase tree at the current poses
    physics/world/queries.zig      the query wrappers World re-exports as methods
    simulation/entities.zig  entities: handles, lifetimes, the link to a body
    runtime.zig          the frame loop, which calls into a game

bench/                 module "bench", a product like the game
  bench.zig            what a number here means
  main.zig             entry point
  src/cases.zig        the scenes and the capacity axes
  src/fixtures.zig     the worlds they are built from, no randomness anywhere
  src/run.zig          one case: build, warm up, measure, tear down
  src/capacity.zig     the sweep that finds where the frame budget breaks
  src/document.zig     the JSON a recorded run is written and read as
  src/baseline.zig     comparing two runs, and the exit code that follows

game/src/              module "game"
  scenes.zig           the room, and the sweep that severs its front wall
  entities.zig         the game's entity kinds, over the engine's entity layer
  Player.zig           what the keys mean, and what shooting does
  Projectile.zig       a grenade in flight, and the crater it leaves
  options.zig          the command line
  modes/               the interactive run mode
  main.zig             entry point
```

The engine owns the frame loop. A game supplies six methods -- `setup`,
`input`, `cameras`, `update`, `postStep`, `drawUi` -- and
`runtime.run` supplies the platform, the renderer, the timestep and the overlay.

Both of those are seams rather than fixed choices. `runtime.run` takes a
platform type and a renderer type as comptime parameters, so `.native` is the
Win32 window and Vulkan while `.headless` is no window and no driver at all --
which is how `make engine-test` runs a real multi-frame loop on a machine with
no GPU. A comptime parameter rather than a vtable, so the seam costs nothing on
the path that ships.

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
  fragment that broke off two milliseconds ago needs no shape conversion. Each
  surface voxel collides as an oriented box, so a turned fragment rests on its
  corner rather than sinking a third of a voxel into the ground.
- The solver **substeps** rather than iterating (TGS Soft), with warm starting
  and a relax pass.
- The frame is a sequence of **phases with barriers**, which is the seam
  parallelism goes in at.
- Debris has a **lifecycle**, not just a birth: small adjacent rubble merges
  into one body, and a fragment that has slept long enough on static ground
  becomes static geometry again — leaving the solver entirely, until something
  shoots it and it falls apart as normal.
- The renderer is **two compute dispatches and a blit**: no render pass, no
  vertex data, no meshes. The voxel grid *is* the scene representation, and the
  shader walks the same chunks and mip summaries the physics does.
- Shooting is answered by **reading back the centre pixel's hit**, so there is
  no second copy of the traversal on the CPU to keep in agreement.
