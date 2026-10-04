# Animation

```cpp
#include <voxel/animation.hpp>
```

`AnimationWorld` owns animation clips and players; a [Scene](scene.md) owns one,
reachable through `Scene::animations()`, the way it owns its `AudioWorld` and
`PhysicsWorld`. The world samples; the scene resolves targets and writes poses.
The clip file itself is [AnimationClipAsset](animation-clip.md).

The world and its players live in the Rust `voxel_animation` crate;
`AnimationWorld` copies each clip into it and keeps the authored
`AnimationClipAsset` for `clip()`. An `AnimationPlayer` is a view of one player
in that world, and a reference or span one of its readers returns, or that
`samples`, `triggers` and `status_changes` return, is valid until the next call
that changes that player.

## AnimationPlayer

```cpp
void add_clip(std::string name, AnimationClipHandle clip);
void remove_clip(std::string_view name);
void clear_clips();
std::span<const AnimationClipEntry> clips() const noexcept;
AnimationClipHandle find_clip(std::string_view name) const noexcept;
bool has_clip(std::string_view name) const noexcept;

struct AnimationPlay {
    float blend_seconds{animation_blend_from_default};
    float speed{1.0F};
    bool from_end{};
};

void play(std::string_view name = {}, AnimationPlay options = {});
void play_backwards(std::string_view name = {},
                    float blend_seconds = animation_blend_from_default);
void play_section(std::string_view name, AnimationSectionRange range,
                  AnimationPlay options = {});
void play_section_with_markers(std::string_view name,
                               AnimationMarkerRange markers,
                               AnimationPlay options = {});
void play_section_backwards(std::string_view name, AnimationSectionRange range,
                            float blend_seconds = animation_blend_from_default);
void play_section_with_markers_backwards(
    std::string_view name, AnimationMarkerRange markers,
    float blend_seconds = animation_blend_from_default);
void play_with_capture(std::string_view name = {}, float duration_seconds = -1.0F,
                       AnimationPlay options = {}, AnimationEasing easing = {});
void queue(std::string name);
void clear_queue();
void pause();
void stop(bool keep_state = false);
void seek(float seconds, bool update = false);
```

`play` with an empty name replays the assigned clip. A negative
`AnimationPlay::blend_seconds` — the default — uses `blend_seconds(from, to)`, which falls back
to `default_blend_seconds()`. A blend keeps the outgoing playback alive with a
weight falling from one to zero over that time; `stop` drops every blend at
once.

`speed` is the playback's own rate and is multiplied by `speed_scale()`; a
negative rate runs the clip backwards, which is all `play_backwards` sets up.

| Reader | Answers |
| --- | --- |
| `playing()` | Whether the clip is advancing |
| `finished()` | Whether the clip ended during the last advance |
| `current_clip()` | The clip being sampled |
| `assigned_clip()` | The clip `play()` with no name would replay |
| `position()`, `length()` | Seconds into, and of, the current clip |
| `playing_speed()` | The effective rate, zero when not playing |
| `current_clip_handle()` | The handle of the clip being sampled |
| `queued()` | The names waiting to play |
| `next(from)` | What `set_next` scheduled after a clip |

`set_enabled(false)` freezes a player: it neither advances nor writes poses.
`set_autoplay(name)` stores the clip name that realization plays (`advance` itself does not),
`set_speed_scale(scale)` multiplies every playback's rate, and
`set_default_blend_seconds(seconds)` and `set_blend_seconds(from, to, seconds)`
set the blend time used when `AnimationPlay::blend_seconds` is negative.

### Sections

```cpp
void set_section(AnimationSectionRange range);
void set_section_with_markers(AnimationMarkerRange markers);
void reset_section();
bool has_section() const noexcept;
const AnimationSection& section() const noexcept;
```

A section is the slice of the clip the player loops, bounces and finishes
within: the position is clamped to it, `Linear` wraps to its start and
`PingPong` turns at both of its ends. `AnimationSectionRange{from, to}` is a pair of seconds and
`AnimationMarkerRange{from, to}` a pair of marker names. A negative bound, or a
marker no clip carries, means the clip's own bound. Marker names are resolved against whatever
clip is playing, on every advance, so one section follows a clip change.
`section()` reads the bounds as resolved by the last advance. A section stays in
effect until `reset_section()`; `play` does not clear it.

### Capture

```cpp
void set_auto_capture(bool capture) noexcept;
void set_auto_capture_duration(float seconds) noexcept;
void set_auto_capture_easing(AnimationEasing easing) noexcept;
bool capture_pending() const noexcept;
```

A capture blends from the pose the targets are *in* — however they got there —
into the clip, rather than from another clip. `play_with_capture` marks the
player pending; the scene reads the pose of every track target before the next
advance and hands it back through `AnimationWorld::apply_capture`, and the
captured pose then fades out over the duration along the easing curve. With
`set_auto_capture(true)` every `play` captures. A capture replaces the
clip-to-clip blends in flight, and a player nobody captures for simply plays.

### Root motion

```cpp
void set_root_motion_target(std::string target);
const AnimationRootMotion& root_motion() const noexcept;
const AnimationRootMotion& root_motion_accumulator() const noexcept;
void reset_root_motion() noexcept;
```

Naming a target takes its position and rotation tracks out of the pose: they
stop being written to the entity and become the motion of the last advance,
`root_motion()`, and its running total, `root_motion_accumulator()`. A wrapped
loop measures both sides of the boundary, so a cycle keeps moving. It is the
game's business to apply it — to a body, a controller, or nothing.

## AnimationWorld

```cpp
AnimationClipHandle add_clip(AnimationClipAsset clip);
const AnimationClipAsset& clip(AnimationClipHandle handle) const;
void destroy_clip(AnimationClipHandle handle);
AnimationClipHandle find_asset_clip(Guid asset) const noexcept;
void bind_asset_clip(Guid asset, AnimationClipHandle handle);

AnimationPlayerHandle create_player();
bool has_player(AnimationPlayerHandle handle) const noexcept;
AnimationPlayer& player(AnimationPlayerHandle handle);
void destroy_player(AnimationPlayerHandle handle);

void advance(float delta_seconds);
void advance(AnimationPlayerHandle handle, float delta_seconds);
void apply_capture(AnimationPlayerHandle handle, std::span<const AnimationSample> pose);
std::span<const AnimationSample> samples(AnimationPlayerHandle handle) const noexcept;
std::span<const AnimationTrigger> triggers(AnimationPlayerHandle handle) const noexcept;
std::span<const AnimationStatusChange> status_changes(AnimationPlayerHandle handle) const noexcept;
std::span<const AnimationPlayerHandle> finished() const noexcept;
```

`advance` refills each player's sample and trigger buffers, which stay valid
until that player is advanced again.

```cpp
struct AnimationSample {
    std::string target;
    AnimationTrackKind kind;
    Vec3 vector;
    Quat rotation;
    bool flag;
};

struct AnimationTrigger {
    std::string clip;
    std::string target;
    std::string event;
    float time;
};
```

A status change is one `Started` or `Finished` for the advance that produced
it; the scene turns it into an `AnimationStatusEvent`.

A sample is the blended value for one target and track kind, already normalised
by the contributing weight. A trigger is one event key crossed during the
advance; seeking crosses nothing, so scrubbing never fires events.

`bind_asset_clip` keeps one runtime clip per asset `Guid`, which is what
`animation_clip_handle` in [scene animation](scene-animation.md) uses to avoid
loading the same `.anim` twice.

## Scene

```cpp
AnimationPlayerHandle create_animation_player(EntityHandle entity);
AnimationPlayerHandle find_animation_player(EntityHandle entity) const noexcept;
EntityHandle animation_player_entity(AnimationPlayerHandle handle) const;
void destroy_animation_player(AnimationPlayerHandle handle);
std::span<const AnimationPlayerHandle> animation_players() const noexcept;
AnimationWorld& animations() noexcept;
void advance_animations(float delta_seconds);
std::span<const AnimationEvent> animation_events() const noexcept;
std::span<const AnimationStatusEvent> animation_status_events() const noexcept;
void capture_animation_pose(AnimationPlayerHandle handle);
```

One player per entity. `advance_animations` resolves every sample's `target`
against the player's entity with `Scene::find_entity`, composes that target's
position, rotation and scale samples into one `set_entity_transform` — so a
rotation track no longer discards a scale track's work — writes flags through
`set_entity_active`, and turns triggers into `AnimationEvent` records naming
both the player's entity and the target. A target with no track of a kind keeps
what its transform already held. Destroying the entity destroys its player.

Before advancing, it reads the current pose for every player waiting on a
capture, which is why `play_with_capture` blends from where the entity actually
is.

The frame order and the behaviour hook are in
[animation.md](../../animation.md).
