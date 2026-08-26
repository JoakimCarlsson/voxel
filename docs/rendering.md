# Rendering

The Vulkan renderer, the window and the debug UI, and how they relate.

Per-function contracts are in the module headers under `render/`, `platform/`
and `ui/`. `render/renderer.zig` and `platform/platform.zig` state the two
seams. This file covers the parts that span them and the mistakes that have
already been made.

## The two seams

Neither is a vtable. `runtime.run` takes a platform type and a renderer type as
comptime parameters, so a missing method is a compile error, every call inlines,
and the Windows/Vulkan path costs exactly what it did before the seams existed.
The choice is made once per executable and never changes inside a run: the demo
is always the Win32 window, a test is always the null backend, and no build
needs two of either at once. A vtable would put an indirect call on every
`isDown` -- several dozen a frame -- and buy nothing.

**Platform**: `open`, `close`, `pump`, `poll`, `surfaceSize`, `setTitle`,
`handles`. Two backends: `platform/window.zig` is the Win32 window,
`platform/Headless.zig` reports a fixed surface, produces no input, and quits
after a set number of frames. Everything crossing the seam is
`platform.Input`, `Size` or `Handles`, so nothing above it names a Win32 type.

**Renderer**: `open`, `close`, `deviceName`, `draw`, `finish`, `describeError`.
Two backends: `render/Gpu.zig` is Vulkan, `render/Null.zig` accepts submissions
and discards them.

Together they are what lets `make engine-test` run a real multi-frame loop with
no window and no Vulkan driver, through `runtime.run(.headless, ...)`, which is
the proof the seams are real rather than decorative.

## What is above the line and what is below it

| Above (plain data, no device) | Below (Vulkan) |
|---|---|
| `Scene` -- the world flattened for a shader | `Device` -- loader, instance, surface, logical device, memory, barriers |
| `view` -- cameras, settings, and the `View` that pairs them | `Swapchain` -- presentation and the blit onto the acquired image |
| `Layer` -- the client-resolution UI surface | `Staging` -- the host-visible arena uploads are copied from |
| `DebugDraw` -- world-space debug geometry | `Pipelines` -- descriptor layouts, sets, the two compute pipelines |
| | `passes` -- recording the raymarch and composite dispatches |
| | `Counters` -- the device counters and timestamps that travel back |
| | `offscreen` -- device image to CPU pixels, and image comparison |
| | `Gpu` -- the frame: uploads, images, submission, presentation |

Dependencies point downwards only. `Gpu` is the one module that knows about all
of them; nothing below it imports `Scene`, `World` or `DebugDraw`. The surface
sits on `Device` rather than `Swapchain` because picking a physical device
depends on which surface it must present to.

`render/golden.zig` is the one file that sits on both sides, because a
golden-image test has to build a world *and* open a device.

## Shape of a frame

Two compute dispatches and a blit. Nothing is rasterised: there is no render
pass, no framebuffer object and no vertex data anywhere in the renderer.

```
World  --Scene.update-->  flat arrays  --staging copy-->  device buffers
                                                              |
                                            raymarch.comp  <--+
                                                  |
                                            scene_image (render resolution)
                                                  |
      Layer (debug UI, client resolution) --> composite.comp
                                                  |
                                            present_image (client resolution)
                                                  |
                                            vkCmdBlitImage --> swapchain image
```

`Gpu.draw` runs the whole sequence in one command buffer and one submit.

## Cameras and views

A camera is data the game owns; the engine holds none, and `view.Camera`'s
defaults put it at the origin looking along -Z rather than anywhere in
particular. `runtime.run` asks the game for its cameras each frame and pairs
each with the engine's render settings and resolution to make a `view.View`,
which is the unit `draw` takes.

`draw` takes a slice of them. Each view is raymarched in order into the one
scene image and the last is what reaches the window, so a second view costs a
full pass and resizes the shared image if its resolution differs. A game that
wants two views *on screen at once* needs a render target per view, which no
backend here has; adding one is where split-screen or a security monitor would
attach.

## Packing the world

The engine stores voxels as a hash map of chunk coordinate to chunk. A shader
cannot walk a hash map, so `Scene.update` flattens it:

| Array | Contents |
|---|---|
| `bodies` | transform, voxel bounds and chunk-table location, one per body |
| `chunk_index` | per body, a dense 3D table of chunk slots over its chunk span |
| `mips`, `rows` | `Chunk.mip` and `Chunk.rows`, verbatim |
| `mats` | one material byte per voxel, four packed per `u32` |
| `materials` | the appearance of every material, indexed by material byte |

The dense chunk table is what replaces the hash lookup. A body spans a handful
of chunks — the demo house is nine — so indexing a small 3D array is cheaper
than hashing and has no failure path; `Scene.no_chunk` marks an absent one.

Transforms change every frame and voxels rarely do, so `Scene` keeps a
signature over each body's handle, solid count, chunk count and bounds. `Gpu`
re-uploads the voxel arrays only when it changes. **A material rewrite that does
not change occupancy is invisible to that signature**; `Scene.invalidate` exists
for it. Nothing in the frame loop does it today.

`Scene` also builds a `physics/Bvh.zig` over the world boxes of the bodies it
packed, indexed by their position in `bodies`, and `Gpu` uploads its nodes and
its order array beside the transforms every frame: 32 bytes a node and 4 bytes a
body, so under 5 kB on any bench scene and under 300 kB even at
`config.budget.bodies` bodies.

This is a second instance of the tree `World` keeps, not a second design. The
node layout, the build and the traversal shape are one module. It is separate
because the two index different things: `World`'s tree is over `Body.Map` slots
at the solver's pose, and this one is over `Scene.bodies` indices at the pose the
shader is actually given, `render_lag` extrapolation included. A tree whose boxes
lagged the transforms beside them would cull a moving body out of its own
image.

## Raymarcher

One primary ray per pixel, plus one shadow ray per lit hit.

Which bodies a ray touches comes from the uploaded BVH: descend from the root,
skipping any node whose box the ray enters later than the nearest hit found so
far, and trace the bodies in the leaves that survive. `pc.bvh.x` is the node
count, and zero -- a frame packed with no tree -- puts the shader back on its
loop over every body, which renders the same image more slowly. `BVH_STACK` in
the shader must match `Bvh.max_stack`.

Per body: transform the ray into the body's voxel lattice, clip to the body's
bounds, then step cell to cell with a 3D DDA. Nearest hit wins. The ground plane
is analytic and handled separately.

This is the same traversal the CPU raymarcher ran, ported line for line, and
`dda_steps_per_ray` on `room_inside` is the regression test for the port; see
`docs/profiling.md` for the current figures. `aabb_tests_per_ray` no longer
reads the body count -- it counts node boxes as well as body boxes, and on
`pile` it is 2.0 where the linear loop made it 61.9.

### Empty-space skipping

Two levels, both jumping to the far side of an empty region instead of stepping
through it:

1. **Absent chunk.** Jump to the chunk boundary.
2. **Empty mip block** inside a chunk that does exist. Jump to the block
   boundary.

Level 2 is the one that matters for a hollow building, and the reason is worth
remembering: the house spans only nine chunks, so its interior air is *inside*
occupied chunks and level 1 never fires. Implementing level 1 alone changed
`dda_steps_per_ray` by nothing at all. Adding level 2 took it from 40.6 to 17.4,
measured on the bare room the demo scene was before it became a house.

`Chunk.mip` is conservative: a stale bit may claim a block is occupied when it is
empty, costing some skipping, but must never claim empty where a voxel is solid,
which would let rays pass through geometry. `Body.refresh` rebuilds mips exactly.

### Normals

The DDA takes the surface normal from the axis it last stepped across. A ray that
hits geometry in the *first* cell it enters has no previous step, so `slab`
returns the axis of the box entry plane for that case.

This is not incidental bookkeeping. When it was a stub returning a constant,
every ray hitting a flat wall got a garbage normal, the shadow-ray offset pushed
*along* the wall instead of away, and the whole surface self-shadowed into black
speckle.

### Layout constants are duplicated in GLSL

`raymarch.comp` hardcodes `Chunk.dim`, `Chunk.mip_block`, the row width and
`appearance.min_transmission`, because a shader cannot read Zig constants.
`Scene.zig` asserts each of them at compile time, so changing `Chunk.dim` fails
the build instead of rendering garbage.

## Materials

How a material *looks* is authored in exactly one place:
`voxel/material/appearance.zig`, one row per material beside its density and its
friction. `Scene.materials` flattens that column at comptime into a buffer the
shader indexes with a voxel's material byte, and `Gpu` uploads it once per
device, because it is comptime data and cannot change.

There used to be a `materialColor` switch in the shader with a colour per index,
and a warning in `material.zig` that a new material needed a shader edit or it
would render magenta. That is gone. The magenta is not: an index past the end of
the buffer still renders in it, which is what a corrupt material byte looks like.

Five numbers per material — albedo, roughness, metalness, transmission, grain —
and each does one visible job:

- **grain** is per-voxel albedo variation, hashed from the voxel's own lattice
  coordinate in two octaves, per voxel and per 4x4x4 block. It is what makes a
  brick wall read as brick rather than as a red rectangle, and the second octave
  is what keeps it from looking like television static. Dirt and brick want a
  lot of it, steel almost none.
- **transmission** above `appearance.min_transmission` also makes the voxel stop
  occluding shadow rays. A window that a primary ray passes through has to let
  the sun through too, or the room behind it is lit as though the glass were
  brick.

## Shading

Sun plus a two-tone hemisphere ambient, a GGX specular lobe, and a Fresnel
weighted reflection. Four parts are worth knowing about.

### The sky is two different things

`SKY_*` is the background a ray that hits nothing returns. `AMBIENT_*` is the
irradiance a surface receives, and it is deliberately dimmer. Lighting surfaces
with the background colour was the first thing tried, and every sunlit surface
washed towards white: sunlit wood came out pale peach instead of wood, because
ambient was contributing as much as the sun.

### Glass costs one extra trace, not one per voxel

A transmissive first hit is shaded as a surface — Fresnel reflection and a
specular lobe on its front face — and then one more ray is traced from just past
that voxel with `pass_through` set, which treats every transmissive voxel as
empty. So a pane is crossed for the price of one ray however many voxels thick
it is, and what comes back is tinted by the glass and dimmed by its
transmission.

The bias is not optional. The second ray has to start at least one voxel past
the hit: the DDA tests the cell it is seeded in, so a ray restarted at the hit
point lands inside the same solid voxel and hits it again.

`physics/query.zig` stops at the transmissive hit too, because it does not read
materials for transparency at all, so shooting at a window breaks the window.

### Ambient occlusion at two scales

Voxels are 10 cm. Classic per-corner voxel AO — eight occupancy taps around the
face that was hit, interpolated across it — therefore darkens a 10 cm crease and
is nearly invisible from across a room. It went in first and looked like nothing
at all.

So there are two terms, multiplied: that one for the crease along an edge, and a
coarse one for the gloom inside a room — fifteen occupancy taps up a hemisphere
around the normal, out to 9 voxels. Both are lookups into the hit body's own
lattice, not rays, so neither sees another body: a crate against a wall darkens
neither.

### Highlights roll off

The last thing `main` does before writing a pixel is compress everything above
0.7 into the rest of the range instead of clipping it. Without it a sunlit
surface clips on every channel at once and loses the colour of its material,
which is what the roof planks did.

### What each toggle costs

The overlay's checkboxes are the measurement, and `make bench` takes the same
three switches. On the `garden` scene at 480x270:

| Run | `gpu_render_ms` | Rays per pixel |
|---|---|---|
| everything on | 0.124 | 1.70 |
| `--no-shadows` | 0.067 | 1.02 |
| `--no-reflections` | 0.114 | 1.69 |
| `--no-ao` | 0.121 | 1.70 |

Shadows are half the cost of the whole shading model, and the reason is the
ground plane: it now casts and receives, so every ground pixel traces one ray
towards the sun. It is also the largest single visual gain here.

Ambient occlusion is nearly free by comparison — fifteen occupancy lookups
against a chunk already in cache, and no ray at all.

Reflection rays are traced only from surfaces smoother than
`REFLECTION_MAX_ROUGHNESS`, which today is steel, glass, copper, plastic and
ice. Everything rougher reflects an analytic sky.

`dda_steps_per_ray` now averages over the shading rays as well, so the port
figures recorded above moved: `room_inside` reads 17.6 where the same scene
without shading rays read 19.7. The counter still measures traversal, but only
compare it against a run with the same shading settings.

## Two resolutions

Independent, and confusing them is why the overlay was once half the screen:

- The **window** is whatever size the user made it.
- The **render target** is the window divided by a scale divisor, default 2. The
  scene is raymarched at that size and upscaled by `composite.comp`.

Render resolution still dominates render cost, though on a GPU the whole render
now sits well under a millisecond at 1080p; see `docs/profiling.md`. The overlay
exposes the divisor as a control.

## Presenting

The compositor writes `present_image` in `R8G8B8A8_UNORM` and `vkCmdBlitImage`
copies it to the acquired swapchain image.

**The blit is not laziness.** A storage image's format qualifier in SPIR-V has to
match its view, and the presentable format belongs to the surface, not to us. A
copy between `R8G8B8A8_UNORM` and `B8G8R8A8_UNORM` would swap the red and blue
channels; a blit converts. So the shader always writes one known format and the
swapchain can be whatever the driver offers. `Swapchain.chooseFormat` still
rejects a format that cannot be a blit destination.

`chooseFormat` also prefers a plain UNORM format over an sRGB one. The shader
does not shade for a transfer function, so an sRGB swapchain would come out
visibly darker than every screenshot the project has.

## One frame in flight

`Gpu.draw` waits on the previous frame's fence before recording the next. That
gives up some CPU/GPU overlap and buys three things:

- descriptor sets can be rewritten every frame with no double buffering,
- a buffer can be reallocated the moment the scene outgrows it,
- the counter readback is simply valid rather than needing a ring.

The wait is accounted to the `present` zone, not `render`. With vsync on it *is*
the display's pace, and charging it to `render` reported a renderer that takes
0.14 ms as one that takes 3.6 ms.

## Shooting does not read back a pixel

It used to. The invocation at the centre of the frame wrote its hit into a small
buffer, which was copied to host memory and read at the start of the next frame,
and `Player.shoot` consumed that. It worked, and it was a dead end: it answered
only for the camera, only along one ray, only after a frame had been drawn, and
only on a machine with a GPU.

`physics/query.zig` answers the same question on the CPU, against the world
rather than against last frame's image, so the readback and its buffer, its
descriptor binding and the shader's `writePick` are gone. What that cost is the
thing the readback was avoiding: a second traversal implementation, which now
has to be kept in agreement with `traceBody` in `raymarch.comp`. Both walk the
same DDA over the same `Chunk.mip` pyramid; change one and change the other.

The counter readback stays, because a counter cannot be computed anywhere but
on the device.

## Debug UI

Five layers, each usable on its own:

| File | Provides |
|---|---|
| `ui/canvas.zig` | rects, lines, alpha, clip stack over a pixel buffer |
| `ui/font.zig` | 5x7 bitmap font, glyphs authored as ASCII art, packed at comptime |
| `ui/ui.zig` | immediate-mode widgets |
| `ui/overlay.zig` | the profiler panel |
| `render/Layer.zig` | the client-resolution surface all of it is drawn onto |
| `render/DebugDraw.zig` | world-space lines, boxes, spheres and arrows |

### The UI is still drawn on the CPU

It is a few hundred rectangles and 5x7 glyphs; putting it on the GPU would buy
nothing. But it can no longer be drawn *into* the scene, because the scene is in
device memory. So it is drawn into a `Layer` at client resolution and uploaded
as an image the compositor blends over the upscaled scene.

`Layer` is **premultiplied by construction**: `clear` zeroes the colour buffer
and `Canvas.blend` mixes towards a colour starting from that zero, which is
exactly premultiplied alpha. The composite is therefore `src + dst * (1 - a)`
with no un-premultiply step, and none should be added.

Coverage lives in a parallel byte plane (`Canvas.alpha`) rather than in the top
byte of the colour, so every existing call site keeps its `0x00RRGGBB` colours
and a canvas with no layer behind it behaves exactly as before.

### Immediate mode

No widget tree. Each frame declares the whole UI in call order; widget-owned
values live in the caller's variables and are passed by pointer.

```zig
ui.beginFrame(canvas, input);
ui.beginPanel("TITLE", rect);
ui.label("{d:.1} FPS", .{fps});
if (ui.button("RESET")) reset();
_ = ui.checkbox("SHADOWS", &settings.shadows);
ui.endPanel();
ui.endFrame();
```

`endFrame` is **required**. A click is detected on the release edge, so the
pressed widget must be released after the widgets have run, not before. Clearing
it in `beginFrame` instead meant clicks never registered at all.

Widget identity is the label plus a per-frame sequence number, so duplicate
labels are still distinct — and identity changes if call order changes.

`ui.hot` is non-zero when the pointer is over a widget. `runtime.zig` uses it to
stop the pointer also driving the camera.

The pointer must be reported in the space the widgets live in, which is client
resolution. `poll` is given that space by the frame loop; get it wrong and every
click lands at a fraction of where it looks.

### The panel sizes itself

A fixed row count is what the overlay used to reserve, and it was wrong in both
directions: too tall on a collapsed panel, too short once the zone list filled
up — and the panel clips its overflow, so what disappeared was the bottom rows,
which is exactly where the checkboxes are.

`beginFitted` sizes a panel from the content the previous frame measured, which
the caller keeps in a `ui.Panel`. Immediate mode cannot know the extent before
the widgets run, so the first frame fills the bounds it was given and every
frame after it fits. Width comes from the widest row any widget asked for,
floored at `min_columns` so the bars and the sparkline stay readable.

Two things follow, and both are the point:

- Collapsing `ZONES` or `DETAIL` shrinks the panel; a long row — a device name,
  a wider number — widens it.
- Anything that still does not fit is counted in `Panel.clipped_rows` and named
  in the title bar (`+3 HIDDEN`), which is always visible. Silent clipping is
  what the fixed row count did.

### Scale follows the window, then backs off

`runtime.uiScaleFor` gives one scale step per 540 pixels of window height,
rounded, clamped to `[1, 6]`: scale 1 at 720p, 2 at 1080p, 3 at 1440p, 4 at 4K.
`--ui-scale` overrides it.

Whichever it gets, the overlay treats it as a **maximum** and steps it down
until the content fits, never below 1, then writes back what it settled on. A
window too short for the panel therefore gets a smaller panel rather than one
whose controls are cut off, and the scale climbs back when a section is
collapsed — at 720p, `--ui-scale 3` reads as 1 with everything expanded and as 3
with both sections closed.

That could oscillate, and does not, because of one detail in `Panel.heightAt`:
it extrapolates linearly from the measured height, while row gaps and padding do
*not* scale. The estimate is therefore too high above the measured scale, so a
scale it claims will fit always does.

### Debug drawing

`DebugDraw` is immediate mode: `line`, `aabb`, `sphere` and `arrow` take world
metres and a `0x00RRGGBB` colour, the store is cleared at the top of every
frame, and a primitive that should stay visible is submitted again next frame.
Every shape expands to line segments as it is submitted, so a sphere costs
`sphere_segments * 3` of the budget.

It draws **onto the `Layer`, not into the scene**: the segments are projected on
the CPU and drawn with `Canvas.line`, which the compositor then blends over the
upscaled scene. So debug geometry is **not depth tested** -- a line behind a
wall is drawn over it. Depth testing would need the scene's depth, which only
the device has, and a debug line you cannot see is worse than one drawn in
front.

`config.budget.debug_lines` segments are allocated once. A submission past that
is dropped and counted in `debug_lines_dropped`, because a full budget is not an
error; see `docs/profiling.md`.

`-Ddebug_draw=false` sets the capacity to zero, so `init` allocates nothing and
every submission returns on a comptime constant rather than a runtime branch.
`make bench` always builds that way, which is why the benchmark measures a frame
with no debug geometry in it at all.

In `make run` the demo submits the room's world box and, once a shot has landed,
an arrow along it and a sphere around its crater. That is the visual check: the
box should hug the house and the arrow should end where the hole is.

### The overlay reads the profiler

Zone and counter figures come from `profile.snapshot`, the last completed
measurement window, so the panel shows exactly what `make bench` would
print. A HUD that computed its own numbers a different way would be a second
source of truth to be wrong.

The `GPU` bar is device time from timestamp queries, not a zone. Zone times come
from the CPU timestamp counter, and dividing one clock's total by the other's
events would be meaningless.

Frame times come from the caller's `State.frame_ms` history instead, because
those need per-frame resolution.

The checkboxes are diagnostics: turning shadows off and watching the frame time
move *is* a measurement of what shadows cost.

## Headless and offscreen

`Gpu.open` with no surface builds a device with no swapchain, renders into an
image nobody presents, and `Gpu.readScene` copies it back as `0x00RRGGBB`
pixels through `offscreen.readImage`. This is the path `make bench` takes, and
it is the only one that works without a display.

The engine still supports drawing a `Canvas` straight onto the read-back pixels,
which is what a screenshot tool would use.

### The golden image

`render/golden.zig` defines one fixed scene -- a concrete floor, a concrete
block and a wooden block, from a fixed camera at 96x54 -- and
`render/testdata/reference.ppm` is the committed frame it renders to. Its test
captures the scene offscreen and compares.

The comparison is not equality, because shading is floating point and rounds
differently between vendors. A frame passes when its **mean per-channel
difference is at most 2.0 of 255** and **at most 2% of its pixels differ by more
than 24 on any channel**. That admits vendor rounding and rejects a real change:
a shading or traversal change moves whole surfaces, not a fraction of a percent
of pixels.

On a machine with no Vulkan driver the test skips itself, so `make engine-test`
still passes there. There is no image without a device.

`make golden` re-renders and overwrites the reference. Run it only when the
image is *meant* to change, and say so in the same commit. `make golden
ARGS="candidate.ppm"` writes elsewhere, for looking before replacing.

One reference image is deliberate. A suite of them is follow-up work, and it
wants a diff image written on failure before it is worth having.

## Verifying visually

Rendering bugs here have twice been invisible to tests, and there is no
screenshot mode any more. Run `make run` and look at the window; `F1` shows the
overlay.

`make run ARGS="--ui-scale 2"` if you need to read small numbers — a 5-pixel `8`
and `0` are genuinely hard to tell apart, which has caused one false bug report.

`C` switches between the demo's two cameras, which is the check that submitting
a different camera changes what is drawn.

## Where the things this renderer does not do would attach

None of these is implemented. They are listed so the seams above are not a dead
end:

- **Shadow maps** would be a third pass in `passes.zig` writing a depth target
  `Gpu` owns, plus a light in `view.Settings`. The raymarcher already casts a
  shadow ray per lit hit, so this is an optimisation of a feature that exists
  rather than a new one, and it earns its keep only once there are many lights.
- **A lighting model** -- more than one light, area lights, indirect -- is
  `view.Settings` growing a light list too large for `passes.RaymarchPush`, so
  it becomes a storage buffer `Gpu` uploads beside the scene. The shading itself
  is entirely inside `raymarch.comp`.
- **LOD** attaches in `Scene.update`, which already decides what is packed and
  at what pose. `Chunk.mip` is a coarser occupancy pyramid already; selecting a
  level per body by distance is a change to what `Scene` writes into `bodies`
  and `mips`, not to the renderer.
- **Streaming** attaches at `Scene`'s signature, which is already the thing that
  decides which megabytes are re-sent. A residency set that evicts a distant
  body's voxel arrays is that mechanism with a policy on top; `Gpu` would need a
  per-body upload rather than the whole-array upload it does now.
