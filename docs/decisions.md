# Decisions

What was tried, what was measured, and what failed. Read this before optimising
or re-opening a design choice.

Entries are append-only. A negative result is as valuable as a positive one: two
performance theories here were confidently wrong, and the cost of rediscovering
that is a day each.

## Format

Each entry: what was believed, what was measured, what was decided. Numbers come
from `zig build bench` on one machine, so treat absolute values as
machine-specific and ratios as portable.

---

## Storage: dense chunks, not an octree

**Considered:** a sparse voxel octree, as most voxel renderers use.

**Decided:** fixed-size dense chunks in a hash map, sparsity by which chunks
exist.

Destruction rewrites voxels constantly. An octree edit restructures nodes; a
chunk edit is a hash lookup and an array store. Random access is O(1) and
meshing and connectivity are cache-linear. An octree remains the right structure
for a distant read-only LOD tier, which does not exist yet.

## Chunk dimension: 32

`Chunk.dim` is comptime specifically so this can be re-measured. 32 gives 32 KB
of material per chunk, which is L1-sized; 16 gives 4 KB and localises post-edit
work better, at eight times the chunk bookkeeping.

**Not yet measured.** Worth doing once destruction is heavier.

## Solver: substepping, not iteration

**Decided:** substepped sequential impulses with compliant normal constraints,
rather than more iterations of a single step.

A destruction engine's normal case is high mass ratios and deep piles — a slab
resting on gravel — which is where iterating one step goes soft and sinks. See
`docs/physics.md` for the mechanism.

## Speculative contact margin

**Symptom:** bodies rested at the correct height with near-zero penetration but
never slept. Angular velocity spiked intermittently.

**Cause:** body-vs-body contacts only existed after real penetration, so the
contact set flickered between "no contact, free fall" and "deep penetration,
large push-out". Warm starting amplified the wobble into a launch.

**Fix:** `contacts.probe` returns a signed distance, and contacts are generated
up to half a voxel before touching.

**Result:** settling went from never to under 50 frames, with zero drift and
zero residual penetration.

Loosening the sleep thresholds instead would have hidden the cause. Do not.

## Bounds caching — 75x

**Two wrong theories first**, both plausible, both stated confidently:

1. "It is the per-step hashmap lookups." Caching the chunk pointer across DDA
   steps took `chunk_lookups_per_dda_step` from 1.0 to 0.04 and the frame from
   80 ms to 72 ms. Real, minor.
2. "Rays cross empty space one voxel at a time, so it needs empty-space
   skipping." Wrong for this case: `dda_steps_per_ray` was 1.8.

**Actual cause,** found by adding a counter rather than reasoning: `Grid.bounds`
was called once per ray per body, scanning every chunk's occupancy rows.
`grid_rows_scanned_per_ray` read 4096; 581 M row reads per frame.

**Fix:** `Body.bounds_cache`, rebuilt in `refresh`.

**Result:** 487 ms → 6.5 ms per frame on `room`, 75x. The counter stays in the
profiler so a regression is visible.

A second instance of the same bug surfaced immediately: fragments created by
collapse rebuilt their surface list by hand instead of calling `refresh`, so they
never got a bounds cache. `room_cut` went 74.3 ms → 7.9 ms. Lesson: go through
`refresh`, never rebuild derived data piecemeal.

## Render threading — 5.6x

Bands of framebuffer rows across `std.Io.Group`. Bands partition the output, so
no locking. Measured 50.6 ms → 9.05 ms from 1 band to 16 on `room_inside`.

Counters had to become thread-local with a merge at the barrier: `dda_steps` is
the innermost loop in the engine, and an atomic there would cost more than it
measures.

## Empty-space skipping — chunk level alone does nothing

**Believed:** skipping absent chunks would fix `room_inside`, where
`dda_steps_per_ray` was 40.6.

**Measured:** implementing it changed `dda_steps_per_ray` by nothing at all. The
room spans only 8 chunks, so its hollow interior sits *inside* occupied chunks
and the skip never fires.

**Fix:** a second level — a 64-bit mip per chunk, one bit per 8-cubed block.

**Result:** `dda_steps_per_ray` 40.6 → 17.4; `room_inside` at 1080p 85.9 ms →
51.4 ms.

If a future scene is built from many sparse bodies rather than one hollow shell,
the chunk-level skip will start earning its keep. It is not dead code.

## Overlay drawn at window resolution

**Symptom:** the debug panel filled half the window and its bottom was clipped.

**Cause:** it was drawn into the 480x270 render target, which is then stretched
to the window. It scaled 1:1 with the window, so it always occupied the same
*fraction* of it.

**Fix:** `Window.beginComposite` upscales the scene into a client-resolution
buffer; the overlay draws into that.

A debug overlay wants constant apparent size — resizing should reveal more scene,
not a bigger panel.

## Render resolution follows the window

The render target was a hardcoded 480x270, which was a number that ran rather
than a decision. It now derives from the window with a divisor the overlay
exposes, because resolution is the dominant cost on a CPU raymarcher: 1080p is 16
times the pixels of 480x270.

## `-Doptimize` default

Defaults to ReleaseFast, since Debug raymarching looks like a broken engine.

Implemented by declaring the option by hand. Passing
`preferred_optimize_mode` to `standardOptimizeOption` replaces `-Doptimize=` with
`-Drelease`, which silently breaks the flag everyone types — see the comment in
`build.zig`.

## Documentation style

Doc comments state contracts, not rationale, and do not cite who invented an
algorithm. See `docs/style.md`. Rewriting the codebase to this standard surfaced
three real bugs: a doc comment attached to the wrong function, a dropped function
parameter, and a deleted constant.

---

## Open, with the diagnosis already done

1. **`pile`: `aabb_tests_per_ray` = 73.** Every ray tests every body. Rays need a
   spatial index. Largest single win available.
2. **`room_inside`: `dda_steps_per_ray` = 17.4.** Grazing rays along a wall still
   step a lot. A third skip level or a distance field.
3. **Sleeping.** `awake_fraction` stays above zero on `room_cut` and `pile` long
   after they should settle, with `warm_start_hit_rate` at 0.04–0.31. Same class
   as the speculative-margin bug, not the same instance.
4. **No stress model.** Structures stand until disconnected instead of sagging
   first. The intended differentiator, and the one part with no reference
   implementation to copy.
