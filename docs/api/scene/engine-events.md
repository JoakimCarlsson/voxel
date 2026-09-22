# Engine events

```cpp
#include <voxel/engine_events.hpp>
```

Typed buffered events for the two things gameplay most often reacts to. They
carry handles and copied values, never borrowed pointers into mutable storage,
and are delivered at defined boundaries rather than from inside the solver.

There is no global string message bus: game-specific events are game code, and
direct calls go through typed component references.

## `ContactEvent`

| Member | Notes |
| --- | --- |
| `ContactPhase phase` | `Began`, `Persisted` or `Ended`. |
| `EntityHandle first`, `second` | Invalid when the body has no entity. |
| `Vec3 point`, `normal` | |
| `float impulse`, `closing_speed` | From the first manifold point. |

Produced from `PhysicsWorld::contact_events` after each fixed step and mapped
to entities by the runtime.

## `VoxelDestructionEvent`

| Member | Notes |
| --- | --- |
| `EntityHandle source` | The entity that was hit. |
| `EntityHandle fragment` | The piece that split off; equal to `source` when it survived. |
| `VoxelBodyHandle body` | |
| `bool retained_source` | |

Produced from `Scene::voxel_body_splits`. Consumers check liveness before
using a handle, because destruction is queued.

## `AnimationEvent`

| Member | Notes |
| --- | --- |
| `EntityHandle player` | The entity whose animation player fired it. |
| `EntityHandle target` | The track's target entity; invalid when the path resolved to nothing. |
| `std::string clip` | The clip that was playing. |
| `std::string name` | The event key's name. |
| `float time` | Where the key sits in the clip, not the frame time. |

Produced from `Scene::advance_animations` for every event key crossed during
that advance. Seeking crosses nothing, so scrubbing fires no events.

## `AnimationStatusEvent`

| Member | Notes |
| --- | --- |
| `EntityHandle player` | The entity whose animation player changed state. |
| `std::string clip` | The clip that started or finished. |
| `AnimationStatusKind status` | `Started` or `Finished`. |

Produced from `Scene::advance_animations` and read through
`Scene::animation_status_events`. A clip that ends and chains into the next one
reports the finish and the start in that order, in the same advance.

See also: [Behavior](behavior.md), [Scene runtime](scene-runtime.md),
[Physics world](../physics/physics-world.md).
