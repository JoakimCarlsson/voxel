# Scene runtime

```cpp
#include <voxel/scene_runtime.hpp>
```

Owns the gameplay side of a loaded scene: the [behaviours](behavior.md), the
spawn queue, the scene transition queue and the [event](engine-events.md)
delivery. The engine's frame loop creates one alongside the `Scene` and passes
both to the application through `AppContext`.

The editor never simulates, so its runtime holds nothing: no game code is
loaded into the editor process.

## Construction

```cpp
SceneRuntime(Scene& scene, AssetLibrary& assets,
             const ComponentRegistry& registry);
```

Non-copyable, with a pimpl. Destruction tears every behaviour down.

## Loading

| Method | Notes |
| --- | --- |
| `void load(const SceneAsset& asset)` | Validates, realises, constructs and initialises synchronously. On failure everything created is destroyed and `error()` explains why. |
| `void queue_scene(SceneAsset asset)` | Validates immediately and replaces the scene at the next structural boundary. Invalid input leaves the current scene running. |
| `void unload()` | |
| `bool loaded() const noexcept`, `const std::string& error() const noexcept` | |
| `std::span<const std::string> diagnostics() const noexcept` | Unavailable types and unresolved references. |

After a teardown a realisation failure enters a reported empty state: there is
no transactional rollback of a destroyed scene.

## Spawning

| Method | Notes |
| --- | --- |
| `SpawnToken spawn(SpawnRequest request)` | Queues a prefab, its placement, its parent and its property overrides. |
| `SpawnResult spawn_result(SpawnToken token) const` | `Pending`, `Succeeded` with the new root handle, or `Failed` with a message. |
| `void queue_destroy(EntityHandle entity)` | |

Spawning is two-stage on purpose: configuration is complete before gameplay
starts. A newly spawned behaviour first updates on the following frame or step.

## Frame integration

| Method | Called | Notes |
| --- | --- | --- |
| `void fixed_update(const FixedFrameInfo& frame)` | After the application's fixed update, before `Scene::step_physics` | |
| `void after_physics_step()` | After each step | Collects and dispatches that step's contact and destruction events. |
| `void update(const FrameInfo& frame)` | After the application's update | Refreshes activation first, so enable and disable land before updates. |
| `void structural_boundary()` | After the user interface, before transform resolution | Detaches pending requests, tears down behaviours on dying entities, flushes the destroy queue, then applies a queued scene replacement or realises the spawns. |

Destruction requested from a callback is queued for the next boundary and never
recursively flushed.

## Behaviour lookup

| Method | Notes |
| --- | --- |
| `Behavior* find_behavior(Guid component) const noexcept` | |
| `Behavior* find_behavior(EntityHandle entity, std::string_view type) const` | Throws when several instances exist: use the plural form or a component reference. |
| `std::vector<Behavior*> find_behaviors(EntityHandle entity, std::string_view type) const` | |

## Events

`subscribe_contacts(Behavior&)`, `subscribe_voxel_destruction(Behavior&)` and
`subscribe_animation_events(Behavior&)` scope a subscription to that behaviour;
it is discarded when the behaviour is destroyed. `contacts()`, `destructions()`,
`animation_events()` and `animation_status_events()` expose the current step's
or frame's buffers for code that prefers to poll.

## Animation

`update` advances the scene's animation players and delivers their event keys
and their started and finished notifications before any behaviour's `update`, so a behaviour reacting to an event sees the
pose that fired it. `set_animating(bool)` gates that pass; the engine sets it
from `App::plays_animation`, and the editor turns it off.

## Particles

`update` advances the scene's particle emitters after every behaviour's
`update`, so a `restart()` or `burst()` requested there shows in the same
frame. `set_playing_particles(bool)` gates that pass and `playing_particles()`
reads it; the engine sets it from `App::plays_particles`. See
[Particles](../../particles.md).

See also: [Behavior](behavior.md), [Scene realisation](scene-realization.md),
[Engine](../engine.md).
