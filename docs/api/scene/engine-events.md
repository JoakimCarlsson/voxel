# Engine events

```rust
use voxel_engine::prelude::{
    AnimationEvent, AnimationStatusEvent, ContactEvent, VoxelDestructionEvent,
};
```

Typed buffered events for the two things gameplay most often reacts to. They
carry handles and copied values, never borrows of mutable storage, and are
delivered at defined boundaries rather than from inside the solver. All of them
are `Copy` or `Clone` plain data.

There is no global string message bus: game-specific events are game code, and
direct calls go through typed component references.

A behaviour receives them through the [`Behavior`](behavior.md) callbacks after
subscribing with `BehaviorContext::subscribe_*`; code that prefers to poll
reads `Runtime::contacts`, `destructions`, `animation_events` and
`animation_status_events`.

## `ContactEvent`

| Member | Notes |
| --- | --- |
| `phase: ContactPhase` | `Began`, `Persisted` or `Ended`. |
| `first: Handle`, `second: Handle` | Invalid when the body has no entity. |
| `point: Vec3`, `normal: Vec3` | The normal points from the first body to the second. |
| `impulse: f32`, `closing_speed: f32` | From the first manifold point. |

Produced from the physics world's contact events after each fixed step
(`Scene::contact_events`) and mapped to entities by the runtime.

## `VoxelDestructionEvent`

| Member | Notes |
| --- | --- |
| `source: Handle` | The entity that was hit. |
| `fragment: Handle` | The piece that split off; equal to `source` when it survived. |
| `body: Handle` | The voxel body of the piece. |
| `retained_source: bool` | |

Produced from `Scene::voxel_body_splits` (`Scene::voxel_destruction_events`).
Consumers check liveness before using a handle, because destruction is queued.

## `AnimationEvent`

| Member | Notes |
| --- | --- |
| `player: Handle` | The entity whose animation player fired it. |
| `target: Handle` | The track's target entity; invalid when the path resolved to nothing. |
| `clip: String` | The clip that was playing. |
| `name: String` | The event key's name. |
| `time: f32` | Where the key sits in the clip, not the frame time. |

Produced from `Scene::advance_animations` for every event key crossed during
that advance. Seeking crosses nothing, so scrubbing fires no events.

## `AnimationStatusEvent`

| Member | Notes |
| --- | --- |
| `player: Handle` | The entity whose animation player changed state. |
| `clip: String` | The clip that started or finished. |
| `status: AnimationStatusKind` | `Started` or `Finished`. |

Produced from `Scene::advance_animations` and read through
`Scene::animation_status_events`. A clip that ends and chains into the next one
reports the finish and the start in that order, in the same advance.

See also: [Behavior](behavior.md), [Scene runtime](scene-runtime.md),
[Physics world](../physics/physics-world.md).
