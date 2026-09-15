# Audio zones

```cpp
#include <voxel/audio_zone.hpp>
```

A zone is a transformable box that says how a region sounds. Zones are an
artistic control, not a geometry simulation: a room can sound like a room
without tracing thousands of reflections, and a cave or an underwater region
can be deliberately exaggerated.

## `AudioEnvironment`

The blendable state a zone contributes:

| Member | Default | Notes |
| --- | --- | --- |
| `reverb` | send 0, decay 1.2 s, damping 0.5 | See `AudioReverb` in [Audio values](audio.md). |
| `high_frequency_damping` | 0 | Closes the low-pass on every non-master bus. |
| `ambient_gain` | 1 | Scales voices on the `ambient` bus. |

`blend(from, to, weight)` interpolates every field and clamps the weight to
[0, 1]. A scene's own default environment lives in `SceneSettings::acoustics`
and is normally the outdoor one.

## `AudioZoneSettings`

| Member | Default | Notes |
| --- | --- | --- |
| `half_extents` | 1 m cube | Local half extents, clamped to at least zero. |
| `priority` | 0 | Resolves overlaps between zones declared mutually exclusive. |
| `exclusive` | false | An exclusive zone suppresses lower-priority ordinary zones. |
| `transition_distance` | 1 m | Half the width of the crossfade across the boundary. |
| `transition_seconds` | 0.35 | How long a parameter takes to follow a change. |
| `environment` | default | What the zone sounds like. |
| `ambience` | none | Optional looping ambience resource. |

## `AudioZone`

A zone carries an enabled flag, a world `Transform` taken from its entity, and
its settings. `set_settings` clamps the half extents and the transition values.

`weight_at(world_position)` is the zone's contribution at a point: 1 well
inside, 0.5 exactly on the boundary and 0 once `transition_distance` outside,
falling off smoothly through the signed distance to the box. A disabled zone
contributes nothing.

[`AudioWorld`](audio-world.md) evaluates the listener's zones every frame in
priority order, then handle order, so equal priorities are resolved the same
way every run. The weights are blended over the scene default and the result
follows the longest transition time in play. Abrupt entry, teleport and scene
replacement still ramp unless `AudioWorld::reset_environment` is called.

## Obstruction

```cpp
struct AudioObstructionSettings {
    bool enabled{true};
    std::uint32_t queries_per_frame{8};
    float maximum_distance{60.0F};
    float attack_seconds{0.12F};
    float release_seconds{0.35F};
    float direct_gain{0.35F};
    float low_pass{0.25F};
};
```

`direct_gain` and `low_pass` are what a fully obstructed source is reduced to.
`AudioObstructionQuery` names the source and the two world points a ray should
join; the scene layer casts it and reports back. One binary ray per source is
enough for the first version, and the budget, the audibility ordering and the
attack and release smoothing are what keep it cheap and click-free.

Acoustic absorption and transmission are separate authored material data. Until
that contract exists, obstruction uses this one global tuning profile; it is
never inferred from voxel colour, visual roughness or physics density.

See also: [Audio values](audio.md), [Audio world](audio-world.md),
[Scene audio](../scene/scene-audio.md), [Scene assets](../authoring/scene-asset.md).
