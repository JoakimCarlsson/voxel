# Water

```rust
use voxel_engine::prelude::{WaterColumn, WaterField, WaterSample, WaterWorld};
use voxel_engine::render::WaterSettings;
```

Rivers, lakes and seas: columns of water that flow over the ground, float what
is lighter than they are, and are drawn as a surface that mirrors the world and
shows what lies under it.

Exactly one `WaterWorld` (`voxel_stage::WaterWorld`) exists per
[Scene](scene.md), reached with `scene.water()` and `scene.water_mut()`. It is
always present, starts with no water and is runtime state: it is not authored,
saved or shown in the editor.

The water is a height field: one depth of water per column of ground. It runs
downhill, pools, fills a hole dug beside it and levels out. It cannot stand in
a cave under other water, fall freely as a waterfall or splash; a steep drop is
a fast, thin sheet of water running down the slope.

The engine knows no terrain. A game says where the ground is and where water
rests, through a closure that answers a `WaterColumn` for a world X and Z, and
tells the field again when the ground changes.

## `WaterColumn`

| Member | Meaning |
| --- | --- |
| `bed: f32` | World height of the ground. |
| `level: f32` | World height the water rests at. Anything at or below `bed` holds no water; `voxel_stage::water::NO_WATER` says there is none to draw at all. |
| `const fn dry(bed) -> Self` | Ground with no water of its own. |
| `const fn filled(bed, level) -> Self` | Ground whose water rests at `level`. |

## The simulated field

A `WaterField` is a rectangle of simulated columns, usually kept around the
player.

| Member | Notes |
| --- | --- |
| `fn new(center: [f32; 2], cell: f32, dims: [u32; 2], column) -> Self` | `dims` columns of `cell` metres around a world X and Z, each asked of `column` and filled to its resting level. `cell` is at least 0.05 and each side 4 to 1024 columns. |
| `fn recenter(&mut self, center, column) -> bool` | Moves the field in whole columns. Columns both places share keep their water; new ones are asked of `column`. False when it did not move. |
| `fn set_bed(&mut self, x, z, bed)` | The ground under one column changed, after digging for one. The water in it stays. |
| `fn add_water(&mut self, x, z, meters)` | Adds depth to one column; negative takes it away. |
| `fn displace(&mut self, x, z, meters)` | Adds one column's worth of depth spread over a column and the eight around it, as a mound. |
| `fn set_level_pull(&mut self, per_second)` | How strongly a column that rests under water is held to its resting level; 0.3 by default, 0 for none. |
| `fn sample(&self, x, z) -> Option<WaterSample>` | The water at a point; `None` where it is dry or outside. |
| `fn step(&mut self, seconds)` | Advances the water; the scene does this in its physics step. |
| `fn volume(&self) -> f64` | Cubic metres of water in the field. |
| `fn origin`, `fn cell`, `fn dims`, `fn contains(x, z)` | Where the field is. |

`scene.water_mut().set_field(Some(field))` puts it in the scene, and
`field()` and `field_mut()` reach it.

Each step, every column pushes water to its four neighbours through a pipe:
the flow in a pipe speeds up with the difference between the two surfaces and
slows with friction, more so in shallow water, and a column never gives more
than it holds. The columns on the rim of the field are put back to their
resting level every step, so the rim is where a river enters and leaves and
where a sea stays level. Water is conserved everywhere else, except for the
level pull, which exists because a game's resting levels rarely agree exactly
along a river.

The step is explicit and stable for the engine's fixed step with cells of
0.2 m and more; water deeper than 4 m flows as if it were 4 m deep.

## The backdrop

Beyond the field, `set_backdrop(origin, cell, dims, column)` draws still water
from a coarse grid of columns, each side 2 to 2048: the whole of a lake or a
sea, at the resting level. A column whose level is below its ground still
carries the level, so the surface meets the shore where the ground rises
through it. `clear_backdrop()` removes it. Where the field lies inside the
backdrop, the field is drawn.

## `WaterSample` and reading water

`WaterWorld::sample(x, z)` answers for the field inside it and for the
backdrop beyond.

| Field | Meaning |
| --- | --- |
| `surface: f32` | World height of the surface. |
| `depth: f32` | Metres of water under it. |
| `velocity: Vec3` | How the water moves; Y is zero, and the backdrop's is still. |

A game uses it to make a character swim, to carry it downstream or to place
effects.

## Bodies in water

Every physics step, each dynamic [voxel body](../voxel/voxel-body.md) in water
is pushed up by the weight of the water its submerged voxels displace and
dragged towards the water's velocity, with the forces applied where the voxels
are. A body lighter than water rises, rights itself and drifts with the
current; a heavier one sinks to the bed. Densities are those of the body's
[materials](../voxel/material.md): wood floats, rock sinks. The lift is worked
out for where each voxel will be at the end of the step and capped at 1.6 times
the body's weight, and the drag at what takes 15% of the body's slip away in a
step, so something far lighter than water, a leaf, settles on the surface
instead of bouncing on it.

Inside the simulated field a body also moves the water. Every sampled voxel
within 0.6 m of the surface that moves up or down faster than 0.25 m/s, in
water deeper than 0.3 m, shifts four times the volume it sweeps into the
columns under it, or out of them, at most 0.4 m of one column a body and step.
What lands in water raises a mound that spreads as waves.

Only columns deeper than 12 cm are drawn at their own surface. A shallower or
dry one beside such water is drawn at that water's level, and any other not at
all, so the surface meets a bank flat instead of following a film of water up
it.

## `WaterSettings`

`settings()` and `settings_mut()` reach the
`voxel_render::frame::WaterSettings` of the world.

| Field | Default | Meaning |
| --- | --- | --- |
| `enabled: bool` | `true` | False draws no water; it still flows and floats. |
| `absorption: Color` | `{0.5, 0.2, 0.17}` | What a metre of water takes out of each colour passing through it. |
| `scatter: Color` | `{0.012, 0.04, 0.042}` | The colour deep water scatters back. |
| `ripples: f32` | `1` | Scales the small ripples. |
| `foam: f32` | `1` | Scales the foam on shallow and fast water. |

The surface mirrors the world and the sky along one traced ray, shows what lies
under it dimmed and tinted by the water in between, catches the sun, and
carries ripples that drift with the flow. How it is rendered is in
[Rendering](../../rendering.md#water-pass).

## Example

```rust
let ground = |x: f32, z: f32| WaterColumn::filled(height_at(x, z), 0.0);

let water = scene.water_mut();
water.set_backdrop([-512.0, -512.0], 4.0, [257, 257], ground);
water.set_field(Some(WaterField::new([0.0, 0.0], 0.4, [256, 256], ground)));

// Each frame: follow the player, and read the water at their feet.
if let Some(field) = scene.water_mut().field_mut() {
    field.recenter([player.x, player.z], ground);
}
if let Some(water) = scene.water().sample(player.x, player.z) {
    let under = water.surface - player.y;
}

// After digging: tell the water where the ground is now.
if let Some(field) = scene.water_mut().field_mut() {
    field.set_bed(x, z, new_height);
}
```

## Cost

A field of 256 by 256 columns steps in about a millisecond on one core. The
surface costs one traced reflection ray and one shadow ray per water pixel in
the composite; at 1920 by 1080 on an RTX 4070 Ti, a river filling a third of
the view added about 1.5 ms.

See also: [Scene](scene.md), [Voxel body](../voxel/voxel-body.md),
[Foliage](foliage.md), [Weather](weather.md).
