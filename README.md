# voxel-destruction

A voxel destruction engine in Zig 0.16. Everything is voxels, everything can be
broken, and what is left has to hold itself up or fall.

Rendering is a Vulkan compute shader. No GLFW, no SDL, no generated bindings:
the window is raw Win32 and `vulkan-1` is loaded at run time from ~70
hand-written declarations. The only external tool is `glslc`, from the Vulkan
SDK, to compile the two shaders.

```
make run          # window: shoot the room
make test         # the test suite, plain and instrumented
make bench        # profiling scenes, no window
make engine-test  # the engine on its own, headless: no window, no driver
make golden       # re-render the committed golden reference image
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

`make bench` runs deterministic scenes and reports zones, counters, and
**derived ratios**. Read the derived block first: a total says where time went,
a ratio says why, and each carries a hint about what a bad value means.

```
make bench ARGS="--json"          # one object per scene, diffable
make bench ARGS="--scene pile"    # one scene
make bench ARGS="--width 1920"    # a different render resolution
```

Key metrics: `gpu_render_ms` (device time in the render passes),
`dda_steps_per_ray` (rays crawling empty space), `ns_per_ray` (per-ray setup),
`aabb_tests_per_ray` (wants a spatial index), `warm_start_hit_rate` (low means
the contact set is flickering), `awake_fraction` (should fall to 0 as a scene
settles).

The ray counters are tallied by the shader itself and read back a frame later.
They are compiled out by default -- both the Zig side and the shader's atomics;
`make bench` enables them, or `-Dprofile=true` for the demo.

Measured on an RTX 4070 Ti at 1920x1080. `gpu` is device time in the render
passes; `frame` is the whole frame, simulation included.

| scene | gpu | frame | CPU renderer, before |
|---|---|---|---|
| `room` | 0.083 ms | 0.136 ms | 13.6 ms |
| `room_close` | 0.153 ms | 0.212 ms | 17.5 ms |
| `room_inside` | 0.499 ms | 0.556 ms | 51.4 ms |
| `pile` | 1.674 ms | 2.508 ms | 227 ms |

`pile` used to cost the same 2.5 ms per frame at half that resolution, because
what dominated it was the solver rather than the pixels. Rendering stopped being
the bottleneck in every scene at once; the debris lifecycle has since taken the
solver out of that scene's steady state as well.

## Layout

The engine is a Zig package with its own `build.zig`, and the game depends on it
by path. The game imports the engine; the engine cannot import the game, because
the engine package does not declare it — a compile error, not a convention.

```
engine/                package "voxel", builds and tests on its own
  build.zig
  build.zig.zon
  src/
    core/config.zig      constants and budgets, all preallocated
    core/math.zig        Vec3, IVec3, Quat, Mat3
    core/handle.zig      generational handles and slot map
    core/profile.zig     zones, counters, derived ratios
    voxel/               Chunk, Grid, Body, material, edit, connectivity,
                         stress (the load solve behind progressive failure)
    physics/             contacts (voxel vs voxel), solver (TGS Soft)
    render/renderer.zig  the renderer seam: what is above the line and below
    render/vk.zig        hand-written Vulkan declarations, loaded at run time
    render/Scene.zig     the world flattened into buffers a shader can walk
    render/Device.zig    loader, instance, surface, device, memory, barriers
    render/Swapchain.zig presentation and the blit onto the acquired image
    render/Staging.zig   the upload arena device-local buffers are copied from
    render/Pipelines.zig descriptor layouts, sets, the two compute pipelines
    render/passes.zig    recording the raymarch and composite dispatches
    render/Counters.zig  the device counters and timestamps that travel back
    render/offscreen.zig device image to CPU pixels, and image comparison
    render/golden.zig    the one committed reference image and its tolerance
    render/Gpu.zig       the frame: uploads, images, submission, presentation
    render/Null.zig      the null renderer: accepts submissions, discards them
    render/Layer.zig     premultiplied UI layer the compositor blends
    render/DebugDraw.zig world-space lines, boxes, spheres and arrows
    render/view.zig      cameras, render settings, and the view pairing them
    render/shaders/      raymarch.comp (two-level DDA), composite.comp
    platform/platform.zig the platform seam: window and input interface
    platform/window.zig  Win32 window and input
    platform/Headless.zig no window, no input, a fixed surface size
    ui/                  canvas, 5x7 font, immediate-mode widgets, overlay
    World.zig            bodies, frame phases, collapse, debris
    entity/entities.zig  entities: handles, lifetimes, the link to a body
    runtime.zig          the frame loop, which calls into a game

game/src/              module "game"
  yard.zig             the demo map: a brick tower on a canal quay
  scenes.zig           the room and the tree, and the sweeps that sever them
  entities.zig         the game's entity kinds, over the engine's entity layer
  Player.zig           what the keys mean, and what shooting does
  Projectile.zig       a grenade in flight, and the crater it leaves
  options.zig          the command line
  modes/               the interactive run mode
  main.zig             entry point

tools/
  bench.zig            benchmark scenes
  golden.zig           re-render the golden reference image
```

The engine owns the frame loop. A game supplies seven methods -- `setup`,
`input`, `cameras`, `update`, `postStep`, `drawDebug`, `drawUi` -- and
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
- Structures fail by **load**, not only by disconnection. A pass at the top of
  the collapse phase propagates each voxel's weight down to whatever anchors the
  body, compares it against the material's strength, and fails the worst few per
  frame -- so shooting out the bottom of a wall makes what is above it shed from
  its most loaded voxels over several frames instead of hanging until the last
  connecting voxel is gone.
- Things also **break when they land**. The same load solve runs again after the
  contact solve, with the voxels a body hit the ground on as its supports and the
  closing speed as the load. A body at rest lands on a scale of 1, which is the
  self-weight case, so no second threshold is calibrated: cut a tree off at the
  foot and it sheds foliage and snaps branches where its mass funnels through,
  rather than lying on the lawn in one piece.
- Every material carries **two limits**, one for a load standing on it and one
  for a load arriving all at once. Leaves hold up almost nothing and survive
  almost any fall; glass is the other way round. One column could not do both.
- Debris has a **lifecycle**, not just a birth: small adjacent rubble merges
  into one body, and a fragment that has slept long enough on static ground
  becomes static geometry again — leaving the solver entirely, until something
  shoots it and it falls apart as normal.
- The renderer is **two compute dispatches and a blit**: no render pass, no
  vertex data, no meshes. The voxel grid *is* the scene representation, and the
  shader walks the same chunks and mip summaries the physics does.
- Shooting is answered by **reading back the centre pixel's hit**, so there is
  no second copy of the traversal on the CPU to keep in agreement.
