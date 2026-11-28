# Foliage

```rust
use voxel_engine::prelude::FoliageWorld;
use voxel_engine::render::{FoliageBlade, FoliageSettings};
```

Grass, flowers, reeds and anything else too fine for a 10 cm voxel: patches of
small boxes the renderer draws over the voxel grids and bends in the wind. A
blade can be two centimetres wide, narrow towards its tip, lean any way and
shade from one colour at its base to another at its tip in steps, so a field
of them reads as stacks of voxels far smaller than a grid can hold.

Exactly one `FoliageWorld` (`voxel_stage::FoliageWorld`) exists per
[Scene](scene.md), reached with `scene.foliage()` and `scene.foliage_mut()`. It
is always present, starts empty and is runtime state: it is not authored, saved
or shown in the editor.

The engine draws what it is given and decides nothing. It does not know what
ground grass grows on, how dense a meadow is or what a flower looks like. A game
builds the blades of a patch, usually one patch per piece of ground it streams
in, and replaces or destroys the patch when that ground changes or leaves.

Foliage is drawn and nothing more. It has no collider, nothing collides with it
and it is not part of the [world volume](world-volume.md), so it casts no shadow
and shows in no reflection. It is lit as the ground it stands on: every face of
a blade takes the light, the shadows and the ambient occlusion of an upward
facing surface at that point, so a field in the sun is bright all over and a
field under a tree is in its shade. Fog, exposure and antialiasing treat it
like any other surface.

## `FoliageBlade`

One box, standing on the centre of its base. `FoliageBlade` is
`voxel_render::frame::FoliageBlade`, a plain struct with public fields.

| Field | Default | Meaning |
| --- | --- | --- |
| `position: Vec3` | `{0, 0, 0}` | World position of the centre of the box's base. |
| `width: f32` | `0.03` | Side of the base along X and Z, in metres. |
| `color: Color` | `{0.08, 0.2, 0.04}` | Linear albedo at the base. Channels above 1 are clamped. |
| `height: f32` | `0.3` | Height of the box, in metres. |
| `tip_color: Color` | `{0.24, 0.44, 0.1}` | Linear albedo at the tip. |
| `taper: f32` | `0.5` | Side of the top as a share of the side of the base: 1 is a straight box, 0 comes to a point. Clamped to [0, 1]. |
| `lean_x: f32`, `lean_z: f32` | `0` | Metres the top stands off the base along X and Z at rest. |
| `lift: f32` | `0` | Metres between the root the plant bends about and the base of this box. |
| `sway: f32` | `1` | How far the wind moves the box: 0 stands rigid, 1 is soft grass. |
| `roughness: f32` | `0.9` | Surface roughness, clamped to [0.02, 1]. |
| `emissive: f32` | `0` | Emissive intensity, clamped to at least 0. |

A blade of grass is one box with `lift` 0. A plant made of several boxes stacks
them: a flower is a thin stem and a head whose `position` is the top of the
stem, lean included, and whose `lift` is the stem's height. Boxes that stand
over the same root and count their `lift` from it bend as one plant.

The colour runs from `color` at the base to `tip_color` at the tip. With
`FoliageSettings::step` above zero it changes in steps of that height, each
step a slightly different shade, which is what makes a blade look built of
small voxels; the four sides are drawn at slightly different brightness so the
box reads as a box.

## Patches

| Method of `FoliageWorld` | Notes |
| --- | --- |
| `fn create_patch(&mut self, Vec<FoliageBlade>) -> Handle` | Stores the blades and returns the patch's [handle](../core/handle.md). |
| `fn set_patch(&mut self, Handle, Vec<FoliageBlade>) -> bool` | Replaces the blades. False, changing nothing, for a stale handle. |
| `fn destroy_patch(&mut self, Handle)` | Destroying a stale handle does nothing. |
| `fn has_patch(&self, Handle) -> bool` | False for stale and default handles. |
| `fn patch(&self, Handle) -> Option<&[FoliageBlade]>` | The blades of a patch. |
| `fn patches(&self) -> &[Handle]` | Unordered. |
| `fn blade_count(&self) -> usize` | The blades of every patch together. |

A patch is the unit of culling, of thinning and of upload. The renderer keeps
one vertex buffer per patch and writes it only when the patch is created or
replaced, so blades that do not change cost nothing to keep. Each frame a patch
whose box lies outside the view, or farther than the draw distance, is skipped
whole. Keep a patch compact, a few metres across, so those tests are worth
something: one patch for a whole world is always drawn in full.

## Distance

A field is drawn in full near the camera and with fewer, wider blades farther
away, so it keeps its cover while its cost falls with distance.

Within `detail_distance` of the camera every blade of a patch is drawn at its
own width. Beyond it a patch whose nearest point is `d` metres away draws the
first `detail_distance / d` of its blades, never less than one in
`widen_limit`, and each blade is drawn `d / detail_distance` times as wide,
never more than `widen_limit` times; `FoliageSettings::drawn_share` is that
share. Blades are drawn in the order they were given, so shuffle the blades of
a patch for it to thin evenly instead of from one side, and keep the boxes of
one plant next to each other. Over the last fifth of `distance` the blades
shrink into the ground, and past it nothing is drawn.

## `FoliageSettings`

`settings()` and `settings_mut()` reach the `voxel_render::frame::FoliageSettings`
of the world. The fields are public, but writing one directly skips the clamp,
so use the setters.

| Member | Default | Notes |
| --- | --- | --- |
| `enabled: bool` | `true` | False draws no foliage; the patches are kept. |
| `fn set_distance(&mut self, meters: f32)` | `60` | Metres from the camera beyond which nothing is drawn, clamped to [1, `FoliageSettings::MAX_DISTANCE`], 1000. |
| `fn set_detail_distance(&mut self, meters: f32)` | `10` | Metres within which every blade is drawn at its own width, clamped to [0.5, 1000]. |
| `fn set_widen_limit(&mut self, limit: f32)` | `6` | The most a far blade is widened by, and one over the least share of a far patch that is drawn. Clamped to [1, `FoliageSettings::MAX_WIDEN`], 32. |
| `fn set_sway(&mut self, f32)` | `1` | Scales how far the wind bends every blade. Clamped to at least 0. |
| `fn set_flutter(&mut self, f32)` | `1` | Scales the small restless motion blades keep in still air. Clamped to at least 0. |
| `fn set_step(&mut self, meters: f32)` | `0.025` | Height of a blade's colour steps. 0 shades blades smoothly. Clamped to at least 0. |
| `fn drawn_share(&self, away: f32) -> f32` | | The share of a patch's blades drawn at a distance: 0 when disabled or past `distance`. |

## Wind

Blades bend with [`Weather::wind`](weather.md): a steady lean downwind, gusts
that travel across a field at the wind's own speed, and a flutter of each
plant's own. A blade's top moves farthest and its root not at all, so the bend
grows with the square of the height above the root, scaled by the blade's
`sway` and limited to 60% of that height, on top of the lean the blade has at
rest. With no wind only the flutter is left. The bend is a displacement in the
vertex stage and nothing else follows it: the box a patch is culled by is the
one around its blades at rest, grown by 0.75 m.

## Example

```rust
use voxel_engine::render::{Color, FoliageBlade};

let mut blades = Vec::new();
for index in 0..400 {
    let x = (index % 20) as f32 * 0.1;
    let z = (index / 20) as f32 * 0.1;
    let height = 0.2 + 0.2 * ((index * 7) % 5) as f32 / 5.0;
    blades.push(FoliageBlade {
        position: Vec3::new(x, 0.1, z),
        height,
        lean_x: height * 0.2 * ((index % 3) as f32 - 1.0),
        ..FoliageBlade::default()
    });
}
let stem = 0.35;
blades.push(FoliageBlade {
    position: Vec3::new(1.0, 0.1, 1.0),
    width: 0.02,
    height: stem,
    taper: 0.8,
    ..FoliageBlade::default()
});
blades.push(FoliageBlade {
    position: Vec3::new(1.0, 0.1 + stem, 1.0),
    width: 0.07,
    height: 0.05,
    taper: 1.0,
    lift: stem,
    color: Color::new(0.7, 0.5, 0.05),
    tip_color: Color::new(0.9, 0.7, 0.1),
    ..FoliageBlade::default()
});
let patch = scene.foliage_mut().create_patch(blades);

let settings = scene.foliage_mut().settings_mut();
settings.set_distance(80.0);
settings.set_detail_distance(9.0);
scene.weather_mut().set_wind(Vec3::new(4.0, 0.0, 1.5));
```

## Cost

Every blade drawn is one instanced box of 30 vertices and the pixels it covers,
written straight into the G-buffer; nothing is traced for it. At 1920 by 1080
on an RTX 4070 Ti, a meadow of 1.27 million blades in the scene, drawn out to
72 m with a detail distance of 9 m, changed the GPU time of a 5.9 ms frame by
about 0.1 ms. A blade takes 72 bytes in the scene and 56 on the GPU.

How it is rendered is in [Rendering](../../rendering.md#foliage-pass).

See also: [Scene](scene.md), [Weather](weather.md),
[World volume](world-volume.md), [Voxel grid](../voxel/voxel-grid.md).
