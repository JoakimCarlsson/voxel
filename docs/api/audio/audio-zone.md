# Audio zones

```rust
use voxel_engine::audio::{AudioZone, Environment, ObstructionSettings, ZoneSettings};
```

A zone is a transformable box that says how a region sounds. Zones are an
artistic control, not a geometry simulation: a room can sound like a room
without tracing thousands of reflections, and a cave or an underwater region
can be deliberately exaggerated.

## `Environment`

The blendable state a zone contributes:

| Field | Default | Notes |
| --- | --- | --- |
| `reverb_send`, `reverb_decay_seconds`, `reverb_damping` | 0, 1.2 s, 0.5 | The reverb; see `ReverbSettings` in [Audio values](audio.md). |
| `high_frequency_damping` | 0 | Closes the low-pass on every non-master bus. |
| `ambient_gain` | 1 | Scales voices on the `ambient` bus. |

`blend(from, to, weight)` interpolates every field and clamps the weight to
[0, 1]. A scene's own default environment lives in `SceneSettings::acoustics`
and is normally the outdoor one; at runtime it is
`AudioWorld::set_default_environment`.

## `ZoneSettings`

| Field | Default | Notes |
| --- | --- | --- |
| `half_extents` | 1 m on each axis | Local half extents, clamped to at least zero. |
| `priority` | 0 | Resolves overlaps between zones declared mutually exclusive. |
| `exclusive` | false | An exclusive zone suppresses lower-priority ordinary zones. |
| `transition_distance` | 1 m | Half the width of the crossfade across the boundary. |
| `transition_seconds` | 0.35 | How long a parameter takes to follow a change. |
| `environment` | default | What the zone sounds like. |
| `ambience` | invalid handle | Optional looping ambience resource. |

## `AudioZone`

A zone carries an enabled flag, a world `Transform` taken from its entity, and
its settings (`enabled`, `set_enabled`, `transform`, `set_transform`,
`settings`, `set_settings`). `set_settings` clamps the half extents and the
transition values.

`weight_at(position: Vec3) -> f32` is the zone's contribution at a point: 1 well
inside, 0.5 exactly on the boundary and 0 once `transition_distance` outside,
falling off smoothly through the signed distance to the box. A disabled zone
contributes nothing. The box's basis scale is divided out, so scaling the
entity does not resize the zone.

[`AudioWorld`](audio-world.md) evaluates the listener's zones every frame in
priority order, then handle order, so equal priorities are resolved the same
way every run. The weights are blended over the scene default and the result
follows the longest transition time in play. Abrupt entry, teleport and scene
replacement still ramp unless `AudioWorld::reset_environment` is called.

## Obstruction

```rust
pub struct ObstructionSettings {
    pub enabled: bool,              // true
    pub queries_per_frame: u32,     // 8
    pub maximum_distance: f32,      // 60.0
    pub attack_seconds: f32,        // 0.12
    pub release_seconds: f32,       // 0.35
    pub direct_gain: f32,           // 0.35
    pub low_pass: f32,              // 0.25
}
```

`direct_gain` and `low_pass` are what a fully obstructed source is reduced to.
`ObstructionQuery` names the source and the two world points a ray should join;
the scene layer casts it and reports back. One binary ray per source is enough
for the first version, and the budget, the audibility ordering and the attack
and release smoothing are what keep it cheap and click-free.

Acoustic absorption and transmission are separate authored material data. Until
that contract exists, obstruction uses this one global tuning profile; it is
never inferred from voxel colour, visual roughness or physics density.

See also: [Audio values](audio.md), [Audio world](audio-world.md),
[Scene audio](../scene/scene-audio.md), [Scene assets](../authoring/scene-asset.md).
