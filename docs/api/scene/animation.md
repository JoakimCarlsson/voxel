# Animation

```rust
use voxel_engine::animation::{World, Player, PlayOptions, Clip, Sample, Trigger};
```

`voxel_animation::World` owns animation clips and players; a [Scene](scene.md) owns one, reachable through `Scene::animation()` and `Scene::animation_mut()`, the way it owns its audio world and physics world. The world samples; the scene resolves targets and writes poses. The clip file itself is [ClipAsset](animation-clip.md).

Clips and players are addressed by `Handle`. A `&Player` or `&Output` a reader returns is valid until the next call that changes that player.

## Player

A `Player` is reached with `World::player_mut(handle)` or `Scene::animation_player_mut(entity)`.

```rust
fn add_clip(&mut self, name: &str, clip: Handle);
fn remove_clip(&mut self, name: &str);
fn clear_clips(&mut self);
fn clips(&self) -> &[ClipEntry];
fn find_clip(&self, name: &str) -> Option<Handle>;
fn has_clip(&self, name: &str) -> bool;

pub struct PlayOptions {
    pub blend_seconds: f32,
    pub speed: f32,
    pub from_end: bool,
}

fn play(&mut self, name: &str, options: PlayOptions);
fn play_backwards(&mut self, name: &str, blend_seconds: f32);
fn play_section(&mut self, name: &str, from: f32, to: f32, options: PlayOptions);
fn play_section_with_markers(&mut self, name: &str, from: &str, to: &str, options: PlayOptions);
fn play_section_backwards(&mut self, name: &str, from: f32, to: f32, blend_seconds: f32);
fn play_section_with_markers_backwards(&mut self, name: &str, from: &str, to: &str, blend_seconds: f32);
fn play_with_capture(&mut self, name: &str, duration_seconds: f32, options: PlayOptions, easing: Easing);
fn queue(&mut self, name: &str);
fn clear_queue(&mut self);
fn pause(&mut self);
fn stop(&mut self, keep_state: bool);
fn seek(&mut self, seconds: f32);
```

`PlayOptions::default()` is `blend_seconds: -1.0`, `speed: 1.0`, `from_end: false`. `play` with an empty name replays the assigned clip. A negative `blend_seconds` uses `blend_seconds(from, to)`, which falls back to `default_blend_seconds()`. A blend keeps the outgoing playback alive with a weight falling from one to zero over that time; `stop` drops every blend at once.

`speed` is the playback's own rate and is multiplied by `speed_scale()`; a negative rate runs the clip backwards, which is all `play_backwards` sets up. `seek` moves the position and the next advance samples there without stepping.

| Reader | Answers |
| --- | --- |
| `playing()` | Whether the clip is advancing |
| `finished()` | Whether the clip ended during the last advance |
| `current_clip()` | The name of the clip being sampled |
| `assigned_clip()` | The name `play` with no name would replay |
| `position()`, `length()` | Seconds into, and of, the current clip |
| `playing_speed()` | The effective rate, zero when not playing |
| `current_clip_handle()` | The handle of the clip being sampled |
| `queued()` | The names waiting to play |
| `next(from)` | What `set_next` scheduled after a clip |

`set_enabled(false)` freezes a player: it neither advances nor writes poses. `set_autoplay(name)` stores the clip name that realization plays (`advance` itself does not), `set_speed_scale(scale)` multiplies every playback's rate, and `set_default_blend_seconds(seconds)` and `set_blend_seconds(from, to, seconds)` set the blend time used when `PlayOptions::blend_seconds` is negative. `set_next(from, to)` chains a clip after another.

### Sections

```rust
fn set_section(&mut self, from: f32, to: f32);
fn set_section_with_markers(&mut self, from: &str, to: &str);
fn reset_section(&mut self);
fn has_section(&self) -> bool;
fn section(&self) -> Section;
```

A section is the slice of the clip the player loops, bounces and finishes within: the position is clamped to it, `Linear` wraps to its start and `PingPong` turns at both of its ends. A negative bound, or a marker no clip carries, means the clip's own bound. Marker names are resolved against whatever clip is playing, on every advance, so one section follows a clip change. `section()` returns `Section { from, to, active }` as resolved by the last advance. A section stays in effect until `reset_section()`; `play` does not clear it.

### Capture

```rust
fn set_auto_capture(&mut self, capture: bool);
fn set_auto_capture_duration(&mut self, seconds: f32);
fn set_auto_capture_easing(&mut self, easing: Easing);
fn capture_pending(&self) -> bool;
```

A capture blends from the pose the targets are *in*, however they got there, into the clip, rather than from another clip. `play_with_capture` marks the player pending, with a negative duration taking the auto-capture duration; the scene reads the pose of every track target before the next advance and hands it back through `World::apply_capture`, and the captured pose then fades out over the duration along the easing curve. With `set_auto_capture(true)` every `play` captures. A capture replaces the clip-to-clip blends in flight, and a player nobody captures for simply plays.

### Root motion

```rust
fn set_root_motion_target(&mut self, target: &str);
fn root_motion(&self) -> RootMotion;
fn root_motion_accumulator(&self) -> RootMotion;
fn reset_root_motion(&mut self);
```

Naming a target takes its position and rotation tracks out of the pose: they stop being written to the entity and become the motion of the last advance, `root_motion()`, and its running total, `root_motion_accumulator()`. `RootMotion` holds a `position: Vec3` and a `rotation: Quat`. A wrapped loop measures both sides of the boundary, so a cycle keeps moving. It is the game's business to apply it: to a body, a controller, or nothing.

## World

```rust
fn add_clip(&mut self, clip: Clip) -> Handle;
fn clip(&self, handle: Handle) -> Option<&Clip>;
fn has_clip(&self, handle: Handle) -> bool;
fn destroy_clip(&mut self, handle: Handle);

fn create_player(&mut self) -> Handle;
fn has_player(&self, handle: Handle) -> bool;
fn player(&self, handle: Handle) -> Option<&Player>;
fn player_mut(&mut self, handle: Handle) -> Option<&mut Player>;
fn destroy_player(&mut self, handle: Handle);

fn advance(&mut self, handle: Handle, delta_seconds: f32);
fn advance_all(&mut self, delta_seconds: f32);
fn apply_capture(&mut self, handle: Handle, pose: Vec<Sample>);
fn output(&self, handle: Handle) -> Option<&Output>;
fn finished(&self) -> &[Handle];
```

`advance` and `advance_all` refill each advanced player's `Output`, which stays valid until that player is advanced again.

```rust
pub struct Output {
    pub samples: Vec<Sample>,
    pub triggers: Vec<Trigger>,
    pub status: Vec<StatusChange>,
}

pub struct Sample {
    pub target: String,
    pub kind: TrackKind,
    pub vector: Vec3,
    pub rotation: Quat,
    pub flag: bool,
}

pub struct Trigger {
    pub clip: String,
    pub target: String,
    pub event: String,
    pub time: f32,
}
```

A `StatusChange` is one `Status::Started` or `Status::Finished` for the advance that produced it, with the clip name; the scene turns it into an `AnimationStatusEvent`.

A sample is the blended value for one target and track kind, already normalised by the contributing weight. A trigger is one event key crossed during the advance; seeking crosses nothing, so scrubbing never fires events.

`Scene::animation_clip_handle` keeps one runtime clip per asset `Guid`, so a `.anim` shared by many players is loaded once; see [scene animation](scene-animation.md).

## Scene

```rust
fn create_animation_player(&mut self, entity: Handle) -> Result<Handle, StageError>;
fn find_animation_player(&self, entity: Handle) -> Option<Handle>;
fn animation_player(&self, entity: Handle) -> Option<&Player>;
fn animation_player_mut(&mut self, entity: Handle) -> Option<&mut Player>;
fn animation(&self) -> &World;
fn animation_mut(&mut self) -> &mut World;
fn advance_animations(&mut self, delta_seconds: f32);
fn animation_events(&self) -> &[AnimationEvent];
fn animation_status_events(&self) -> &[AnimationStatusEvent];
fn capture_animation_pose(&mut self, player: Handle);
```

One player per entity. `advance_animations` resolves every sample's `target` against the player's entity with `Scene::find_entity`, composes that target's position, rotation and scale samples into one `set_entity_transform`, so a rotation track no longer discards a scale track's work, writes flags through `set_entity_active`, and turns triggers into `AnimationEvent` records naming both the player's entity and the target. A target with no track of a kind keeps what its transform already held. Destroying the entity destroys its player.

Before advancing, it reads the current pose for every player waiting on a capture, which is why `play_with_capture` blends from where the entity actually is. The editor's preview scene never calls `advance_animations`: its players exist but stand still.

The frame order and the behaviour hook are in [animation.md](../../animation.md).
