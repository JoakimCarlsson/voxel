# Rendering

The Vulkan renderer, the window and the debug UI, and how they relate.

Per-function contracts are in the module headers of `render/Gpu.zig`,
`render/Scene.zig`, `render/vk.zig`, `render/Layer.zig`, `render/window.zig` and
`src/ui/`. This file covers the parts that span them and the mistakes that have
already been made.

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

The dense chunk table is what replaces the hash lookup. A body spans a handful
of chunks — the demo room is 2x1x2 — so indexing a small 3D array is cheaper
than hashing and has no failure path; `Scene.no_chunk` marks an absent one.

Transforms change every frame and voxels rarely do, so `Scene` keeps a
signature over each body's handle, solid count, chunk count and bounds. `Gpu`
re-uploads the voxel arrays only when it changes. **A material rewrite that does
not change occupancy is invisible to that signature**; `Scene.invalidate` exists
for it. Nothing in the frame loop does it today.

## Raymarcher

One primary ray per pixel, plus one shadow ray per lit hit.

Per body: transform the ray into the body's voxel lattice, clip to the body's
bounds, then step cell to cell with a 3D DDA. Nearest hit across all bodies
wins. The ground plane is analytic and handled separately.

This is the same traversal the CPU raymarcher ran, ported line for line, and
the counters agree: `room_inside` reports `dda_steps_per_ray` 17.37 against the
CPU renderer's recorded 17.4, and `pile` reports `aabb_tests_per_ray` 72.95
against its recorded 73. Those two numbers are the regression test for the port.

### Empty-space skipping

Two levels, both jumping to the far side of an empty region instead of stepping
through it:

1. **Absent chunk.** Jump to the chunk boundary.
2. **Empty mip block** inside a chunk that does exist. Jump to the block
   boundary.

Level 2 is the one that matters for a hollow building, and the reason is worth
remembering: the room spans only 8 chunks, so its interior air is *inside*
occupied chunks and level 1 never fires. Implementing level 1 alone changed
`dda_steps_per_ray` by nothing at all. Adding level 2 took it from 40.6 to 17.4.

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

`raymarch.comp` hardcodes `Chunk.dim`, `Chunk.mip_block` and the row width,
because a shader cannot read Zig constants. `Scene.zig` asserts each of them at
compile time, so changing `Chunk.dim` fails the build instead of rendering
garbage.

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
swapchain can be whatever the driver offers. `Gpu.chooseFormat` still rejects a
format that cannot be a blit destination.

`chooseFormat` also prefers a plain UNORM format over an sRGB one. The shader
does not shade for a transfer function, so an sRGB swapchain would come out
visibly darker than every screenshot the project has.

## One frame in flight

`Gpu.draw` waits on the previous frame's fence before recording the next. That
gives up some CPU/GPU overlap and buys three things:

- descriptor sets can be rewritten every frame with no double buffering,
- a buffer can be reallocated the moment the scene outgrows it,
- the pick and counter readbacks are simply valid rather than needing a ring.

The wait is accounted to the `present` zone, not `render`. With vsync on it *is*
the display's pace, and charging it to `render` reported a renderer that takes
0.14 ms as one that takes 3.6 ms.

## Shooting reads back a pixel

There is no CPU raymarcher any more, so "what is the player aiming at" is
answered by the shader: the invocation at the centre of the frame writes its hit
into a small buffer, which is copied to host memory and read at the start of the
next frame.

The consequence is that a pick is **one frame old**. At sixty frames a second
that is well inside the reaction time of the hand pulling the trigger, and it
removes the alternative — a second full traversal implementation on the CPU,
which would have to be kept in agreement with the shader forever.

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
measurement window, so the panel shows exactly what `zig build bench` would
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
pixels. This is the path `--screenshot` and `zig build bench` take, and it is
the only one that works without a display.

In that path the crosshair and the overlay are drawn straight onto the read-back
pixels with a plain opaque `Canvas`, because by then the image is on the CPU
anyway.

## Verifying visually

Rendering bugs here have twice been invisible to tests. Use:

```
zig build run -- --screenshot out/shot.png --width 900 --overlay \
    --cam 7,9.5,10,-0.62,-0.85
```

`--overlay` also prints the same profile window the panel is showing, so the two
can be compared. `--ui-scale 2` if you need to read small numbers — a 5-pixel
`8` and `0` are genuinely hard to tell apart, which has caused one false bug
report.
