# Animation

Animation moves entities over time from authored data. A clip is a `.anim`
asset: a duration, a loop mode and a list of tracks, each addressing one entity
under the player and holding keys. A `voxel.animation_player` component gives an
entity a runtime [AnimationPlayer](api/scene/animation.md) holding a named
library of clips, and the player writes the sampled pose into the scene each
frame.

Voxel models are rigid grids, so there is no skinning, no skeleton and no vertex
weights. A track drives an entity transform, never a bone.

## Clips

The file forms are in [animation clips](api/scene/animation-clip.md).

```text
AnimationClipAsset   name, duration_seconds, loop, step_seconds, tracks[]
AnimationTrack       kind, target, interpolation, enabled, keys[]
AnimationKey         time, vector | rotation | flag | event
```

`target` is an entity path resolved with `Scene::find_entity` from the entity
that owns the player; an empty target is the player's own entity. `step_seconds`
is an authoring convenience: the snap the timeline uses, never a playback rate.

| Track kind | Writes | Between keys |
| --- | --- | --- |
| `position` | The target's local translation | Linear or nearest |
| `rotation` | The target's local rotation | Slerp or nearest |
| `active` | `Scene::set_entity_active` | Steps at the earlier key |
| `event` | Nothing; it fires an `AnimationEvent` | Never interpolated |

Before the first key and after the last, a track holds the nearest key's value.
A track with no keys contributes nothing.

| `AnimationLoopMode` | At the end |
| --- | --- |
| `none` | Stops on the last frame and reports `finished` |
| `linear` | Wraps to the start and keeps playing |
| `pingpong` | Reverses direction at each end |

`.anim` carries its own `format_version`, currently 1, and follows the version
rule in [authoring.md](authoring.md): a mismatch is rejected with a diagnostic,
never migrated.

## Playing

`AnimationPlayer` is the control surface, modelled on Godot's node of the same
name: `play`, `play_backwards`, `queue`, `pause`, `stop`, `seek`, `set_next`,
`set_speed_scale`, `set_blend_seconds`. `play` takes a blend time; a blend keeps
the outgoing clip alive with a falling weight, and both clips are sampled and
mixed until it expires. Positions sum by weight, rotations blend by successive
slerp, and an `active` track takes the heaviest contributor.

When a non-looping clip ends, the player follows `set_next`, then the queue, and
stops if neither names a clip.

## The frame

`Scene::advance_animations(delta)` advances every player, resolves each track's
target, writes the pose and collects the frame's events into
`Scene::animation_events()`. `SceneRuntime::update` calls it before behaviour
updates, so a behaviour reacting to an event sees the pose that fired it, and
the whole pass happens before `resolve_transforms`. A behaviour receives events
by calling `SceneRuntime::subscribe_animation_events` and overriding
`Behavior::animation_event`.

```cpp
void animation_event(const AnimationEvent& event) override {
    if (event.name == "impact") {
        strike();
    }
}
```

An event key is what makes a hit land when the hammer head visually connects
rather than when the button was pressed.

`App::plays_animation` gates the pass. The editor returns false: authored
animation is inert while authoring, exactly as physics and audio are, and the
Animation panel scrubs the clip instead.

## The component

`voxel.animation_player` holds `clips` (an array of `.anim` references),
`autoplay` (a clip name), `speed` and `blend`. Realisation loads each clip once
into the scene's `AnimationWorld`, registers it under the clip's own name, and
plays `autoplay` if the component is enabled.

## Authoring

The Animation panel edits one `.anim`: clip settings, the track list, and the
keys on each track. **Key from selection** writes the selected entity's authored
transform as a key at the playhead, and **Pose selection** writes the sampled
value back onto the selected entity as one undo entry, so a pose can be built in
the viewport with the gizmo and captured.

The same edits are available headless through `voxel anim`, described in
[cli.md](cli.md).
