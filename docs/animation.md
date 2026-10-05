# Animation

Animation moves entities over time from authored data. A clip is a `.anim`
asset: a duration, a loop mode and a list of tracks, each addressing one entity
under the player and holding keys. A `voxel.animation_player` component gives an
entity a runtime [AnimationPlayer](api/scene/animation.md) holding a named
library of clips, and the player writes the sampled pose into the scene each
frame.

Voxel models are rigid grids, so there is no skinning, no skeleton and no vertex
weights. A track drives an entity transform, never a bone.

## Where it lives

Clip sampling, easing, players, blending, section handling, root motion, event
firing and the chaining of the next or queued clip are the Rust crate
`crates/voxel_animation`, reached through `voxel_native`. The C++ side keeps
what is C++ by nature: the `.anim` files and their JSON, the authoring helpers
that edit an `AnimationClipAsset`, the asset-to-clip binding, and the scene
integration. `AnimationWorld` and `AnimationPlayer` are thin facades: the state
lives in Rust, and a player's readers return what the last call or advance left
in it, so a reference they hand out stays valid until the next call that changes
that player.

## Clips

The file forms are in [animation clips](api/scene/animation-clip.md).

```text
AnimationClipAsset   name, duration_seconds, loop, step_seconds, tracks[], markers[]
AnimationTrack       kind, target, interpolation, enabled, keys[]
AnimationKey         time, vector | rotation | flag | event, easing
AnimationMarker      name, time
```

`target` is an entity path resolved with `Scene::find_entity` from the entity
that owns the player; an empty target is the player's own entity. `step_seconds`
is an authoring convenience: the snap the timeline uses, never a playback rate.

| Track kind | Writes | Between keys |
| --- | --- | --- |
| `position` | The target's local translation | Linear, cubic or nearest |
| `rotation` | The target's local rotation | Slerp, cubic or nearest |
| `scale` | The target's local scale | Linear, cubic or nearest |
| `active` | `Scene::set_entity_active` | Steps at the earlier key |
| `event` | Nothing; it fires an `AnimationEvent` | Never interpolated |

Before the first key and after the last, a track holds the nearest key's value.
A track with no keys contributes nothing. The three transform kinds are composed
into one transform per target, so scaling an entity does not undo its rotation.

`cubic` runs a Catmull-Rom spline through the neighbouring keys, which overshoots
where linear would corner. Each key also carries an easing — a transition curve
(`linear`, `sine`, `quad`, `cubic`, `expo`, `circ`, `back`) and which end it eases
(`in`, `out`, `in_out`, `out_in`) — applied to the segment that leaves it. Easing
shapes the time; interpolation shapes the path.

A marker names a time in the clip. It changes no playback by itself; it is what
a section is addressed by.

| `AnimationLoopMode` | At the end |
| --- | --- |
| `none` | Stops on the last frame and reports `finished` |
| `linear` | Wraps to the start and keeps playing |
| `pingpong` | Reverses direction at each end |

`.anim` carries its own `format_version`, currently 1, and follows the version
rule in [authoring.md](authoring.md): a mismatch is rejected with a diagnostic,
never migrated.

## Playing

`AnimationPlayer` is the control surface: `play`, `play_backwards`, `queue`, `pause`, `stop`, `seek`, `set_next`,
`set_speed_scale`, `set_blend_seconds`. `play` takes a blend time; a blend keeps
the outgoing clip alive with a falling weight, and both clips are sampled and
mixed until it expires. Positions and scales sum by weight, rotations blend by
successive slerp, and an `active` track takes the heaviest contributor.

When a non-looping clip ends, the player follows `set_next`, then the queue, and
stops if neither names a clip. A clip starting and a clip finishing are reported
as `AnimationStatusEvent`s, delivered to `Behavior::animation_status` on the
same subscription as event keys.

`play_section(clip, {from, to})` and
`play_section_with_markers(clip, {from, to})` play a slice of a clip: the position is clamped to it, a `linear` loop wraps to
its start and a `pingpong` turns at its ends. The section stays in effect until
`reset_section`, and marker names are resolved against whatever clip is playing.

`play_with_capture(clip, seconds)` blends from the pose the entities are in
rather than from another clip, which is what makes a reaction cut in from an
arbitrary pose without a snap. `set_auto_capture(true)` does it for every
`play`. The scene reads that pose before it advances the players.

`set_root_motion_target(path)` takes one target's position and rotation out of
the pose: instead of moving the entity, the motion of the last advance is
readable as `root_motion()` and its total as `root_motion_accumulator()`, for
the game to apply to a body or a controller. A looping clip measures across the
wrap, so a walk cycle keeps travelling.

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

`App::plays_animation` gates the pass. The editor never runs it: its `voxel_stage` keeps authored
animation inert while authoring, exactly as physics and audio, and the
Animation panel scrubs the clip instead.

## The component

`voxel.animation_player` holds `clips` (an array of `.anim` references),
`autoplay` (a clip name), `speed`, `blend`, `capture` and `root_motion`.
Realisation loads each clip once into the scene's `AnimationWorld`, registers it
under the clip's own name, and plays `autoplay` if the component is enabled. A
non-zero `capture` turns on automatic capture with that duration; `root_motion`
is the entity path whose motion is extracted rather than applied.

## Authoring

The Animation panel is a timeline: transport, a time ruler with a draggable
playhead, markers drawn across it, and a lane per track whose keys are diamonds
you click, drag, insert and delete. The selected key's value, its easing and the
clip's markers are edited below the lanes. Playing or scrubbing poses the clip's entities in the preview scene,
so the viewport shows the motion without the document changing. The interactions
are listed in [editor.md](editor.md).

The same edits are available headless through `voxel anim`, described in
[cli.md](cli.md).
