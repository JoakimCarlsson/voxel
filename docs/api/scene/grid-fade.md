# Grid fade

```rust
use voxel_engine::render::GridFade;
```

How much of a voxel grid the renderer draws, for cross-fading two grids that
cover the same ground, such as a coarse terrain grid and the finer grids that
replace it. Every grid starts fully there. The game drives the value; the
engine never fades a grid by itself. See [Rendering](../../rendering.md).

## On `Scene`

| Method | Notes |
| --- | --- |
| `fn set_voxel_grid_fade(&mut self, grid: Handle, fade: f32, complement: bool)` | `fade` is clamped to `[0, 1]`: `1.0`, the default, is fully there and `0.0` is not drawn. A value that is not a number counts as `1.0`. `complement` selects the complementary dither pattern. Does nothing when the grid is not live. |
| `fn voxel_grid_fade(&self, grid: Handle) -> Option<GridFade>` | `GridFade::OPAQUE` until set; `None` when the grid is not live. |

The fade is render state only. It never changes the grid's cells, `version()`
or `transform_version()`, it is not an authored property and is not saved, and
a grid made by splitting a voxel body starts fully there.

## `GridFade`

`GridFade` is `voxel_render::frame::GridFade`, a `Copy` value. Its `Default`
is `GridFade::OPAQUE`.

| Item | Notes |
| --- | --- |
| `const OPAQUE: GridFade` | Amount `1.0`, not complementary. |
| `const CAST_THRESHOLD: f32` | `0.5`: the amount from which secondary rays count the grid as there. |
| `fn new(amount: f32, complement: bool) -> GridFade` | Clamps `amount` to `[0, 1]`. |
| `const fn amount(&self) -> f32` | The share of the grid's pixels drawn. |
| `const fn complement(&self) -> bool` | Whether the grid takes the complementary pixels. |
| `const fn is_drawn(&self) -> bool` | `amount > 0.0`. |
| `const fn casts(&self) -> bool` | `amount >= CAST_THRESHOLD`. |

## What a fading grid does

- **Primary pass.** Every pixel has a fixed dither threshold that does not
  change from frame to frame. A grid with a fade below one is drawn on the
  pixels whose threshold is below its fade; a complementary grid is drawn on
  the pixels whose threshold is at or above one minus its fade. Two grids with
  fades `f` and `1 - f`, one of them complementary, therefore share the screen
  with every pixel drawn by one of them: a dissolve with no holes. A grid at
  fade `0.0` is not drawn at all and costs the pass nothing.
- **Shadows, ambient occlusion, sky light, reflections, water reflections and
  shadows, fog and particle shadows, the weather cover map.** These trace the
  world volume and the cell indexes, which hold a grid whose fade is at least
  `0.5` whole and leave out one below `0.5`. In a cross-fade exactly one side
  casts at any time, so nothing is doubled and nothing flickers; the hand-over
  is one step at the half-way point.
- **Physics, `Scene` ray casts, picking, particle collision, destruction.**
  They ignore the fade: a grid at fade `0.0` still collides and is still hit.
  Remove the grid, or its body, to take it out of the simulation.

## Cross-fading

Create the incoming grids at fade `0.0`, then each frame raise their fade
towards `1.0` and lower the outgoing grid's from `1.0` to `0.0` with
`complement` set, and remove the outgoing grid when it reaches zero. The two
fades need not add up to exactly one: the dither levels a grid is drawn on are
rounded up, so a sum of one never leaves a pixel to neither grid.

```rust
fn cross_fade(scene: &mut Scene, incoming: &[Handle], outgoing: Handle, progress: f32) {
    for &grid in incoming {
        scene.set_voxel_grid_fade(grid, progress, false);
    }
    scene.set_voxel_grid_fade(outgoing, 1.0 - progress, true);
    if progress >= 1.0 {
        scene.destroy_voxel_grid(outgoing);
    }
}
```

During play, remove the outgoing grid's entity with
`Scene::queue_destroy_entity` instead, as for any structural change.

The dither is softened by the temporal anti-aliasing, which blends
neighbouring pixels of the pattern towards a mix of the two grids. While a
fade is changing, the pixels that change hands start their shadow history
afresh, which shows as a little extra noise in penumbrae for a few frames.
