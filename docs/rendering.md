# Rendering

The Vulkan renderer, the window and the debug UI, and how they relate.

Per-function contracts are in the module headers of `render/Gpu.zig`,
`render/Device.zig`, `render/Swapchain.zig`, `render/Staging.zig`,
`render/Scene.zig`, `render/vk.zig`, `render/Layer.zig`, `platform/window.zig` and
`ui/`. This file covers the parts that span them and the mistakes that have
already been made.

The renderer is four objects. `Device` owns the loader, the instance, the
surface and the logical device, and is where buffers, images and barriers come
from. `Swapchain` owns presentation. `Staging` owns the one host-visible arena
every device-local buffer is copied from. `Gpu` owns the pipelines, the
descriptors and the frame that drives them. The surface sits on `Device` rather
than `Swapchain` because picking a physical device depends on which surface it
must present to.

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

`ui.hot` is non-zero when the pointer is over a widget. `main.zig` uses it to
stop the pointer also driving the camera.

The pointer must be reported in the space the widgets live in, which is client
resolution. `Window.setPointerSpace` is how the caller says so; get it wrong and
every click lands at a fraction of where it looks.

Panel size derives from a character count times `theme.scale`, not a pixel
constant, so raising the scale widens the panel instead of clipping its text.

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

## Headless

`Gpu.open` with no surface builds a device with no swapchain, renders into an
image nobody presents, and `Gpu.readScene` copies it back as `0x00RRGGBB`
pixels. This is the path `make bench` takes, and it is the only one that works
without a display.

The engine still supports drawing a `Canvas` straight onto the read-back pixels,
which is what a screenshot tool would use; nothing in the tree does today.

## Verifying visually

Rendering bugs here have twice been invisible to tests, and there is no
screenshot mode any more. Run `make run` and look at the window; `F1` shows the
overlay.

`make run ARGS="--ui-scale 2"` if you need to read small numbers — a 5-pixel `8`
and `0` are genuinely hard to tell apart, which has caused one false bug report.
