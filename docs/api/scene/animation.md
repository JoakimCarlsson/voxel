# Animation

```cpp
#include <voxel/animation.hpp>
```

`AnimationWorld` owns animation clips and players; a [Scene](scene.md) owns one,
reachable through `Scene::animations()`, the way it owns its `AudioWorld` and
`PhysicsWorld`. The world samples; the scene resolves targets and writes poses.
The clip file itself is [AnimationClipAsset](animation-clip.md).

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
| `queued()` | The names waiting to play |
| `next(from)` | What `set_next` scheduled after a clip |

`set_enabled(false)` freezes a player: it neither advances nor writes poses.

## AnimationWorld

```cpp
AnimationClipHandle add_clip(AnimationClipAsset clip);
const AnimationClipAsset& clip(AnimationClipHandle handle) const;
void destroy_clip(AnimationClipHandle handle);
AnimationClipHandle find_asset_clip(Guid asset) const noexcept;
void bind_asset_clip(Guid asset, AnimationClipHandle handle);

AnimationPlayerHandle create_player();
AnimationPlayer& player(AnimationPlayerHandle handle);
void destroy_player(AnimationPlayerHandle handle);

void advance(float delta_seconds);
void advance(AnimationPlayerHandle handle, float delta_seconds);
std::span<const AnimationSample> samples(AnimationPlayerHandle handle) const noexcept;
std::span<const AnimationTrigger> triggers(AnimationPlayerHandle handle) const noexcept;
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
```

One player per entity. `advance_animations` resolves every sample's `target`
against the player's entity with `Scene::find_entity`, writes translations and
rotations through `set_entity_transform` and flags through `set_entity_active`,
and turns triggers into `AnimationEvent` records naming both the player's entity
and the target. Destroying the entity destroys its player.

The frame order and the behaviour hook are in
[animation.md](../../animation.md).
