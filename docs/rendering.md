# Rendering

The renderer, the window and the debug UI, and how they relate.

Per-function contracts are in the module headers of `render/raymarch.zig`,
`render/window.zig` and `src/ui/`. This file covers the parts that span them and
the mistakes that have already been made.

## Raymarcher

One primary ray per pixel, plus one shadow ray per lit hit. No meshing, no
vertex data.

Per body: transform the ray into the body's voxel lattice, clip to the body's
bounds, then step cell to cell with a 3D DDA. Nearest hit across all bodies
wins. The ground plane is analytic and handled separately.

Three things drive cost — bodies tested, cells stepped, and rays cast — and the
profiler reports each per ray. `docs/profiling.md` defines them and what a bad
value means.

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

### Threading

`renderThreaded` splits the framebuffer into horizontal bands and renders them
concurrently through `std.Io.Group`. Bands partition the output, so no locking
is needed — but the world must not be mutated during a render.

Workers accumulate profiler counters thread-locally and call
`profile.flushThread` before returning. A worker that forgets loses its counts.

Measured scaling: 5.6x from 1 band to 16.

## Two resolutions

Independent, and confusing them is why the overlay was once half the screen:

- The **window** is whatever size the user made it.
- The **render target** is the window divided by a scale divisor, default 2. The
  scene is raymarched at that size and upscaled.

Render resolution dominates cost: 1080p is 16x the pixels of 480x270. The
overlay exposes the divisor as a control.

`main.zig` reallocates the framebuffer when the window size or divisor changes,
and calls `Window.setFramebufferSize` so the blit follows.

## Presenting

`Window` offers two paths:

| Path | Behaviour |
|---|---|
| `present` | blit the framebuffer stretched to the client area |
| `beginComposite` + `presentComposite` | upscale into a client-resolution buffer, draw into that, then blit |

**Overlays must use the composite path.** Drawn into the render target they are
magnified with the scene: at a 480x270 target in an 1780-wide window every UI
pixel becomes nearly four.

The crosshair also draws into the composite, so it stays one pixel wide at any
render scale.

## Debug UI

Four layers, each usable on its own:

| File | Provides |
|---|---|
| `ui/canvas.zig` | rects, lines, alpha, clip stack over a pixel buffer |
| `ui/font.zig` | 5x7 bitmap font, glyphs authored as ASCII art, packed at comptime |
| `ui/ui.zig` | immediate-mode widgets |
| `ui/overlay.zig` | the profiler panel |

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

Panel size derives from a character count times `theme.scale`, not a pixel
constant, so raising the scale widens the panel instead of clipping its text.

### The overlay reads the profiler

Zone and counter figures come from `profile.snapshot`, the last completed
measurement window, so the panel shows exactly what `zig build bench` would
print. A HUD that computed its own numbers a different way would be a second
source of truth to be wrong.

Frame times come from the caller's `State.frame_ms` history instead, because
those need per-frame resolution.

The checkboxes are diagnostics: turning shadows off and watching the frame time
move *is* a measurement of what shadows cost.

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
