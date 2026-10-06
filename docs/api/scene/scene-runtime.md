# Scene runtime

```rust
use voxel_engine::{Runtime, Services, SpawnRequest};
```

`voxel_engine::Runtime` owns the gameplay side of a loaded scene: the
[behaviours](behavior.md), the spawn queue, the scene transition queue and the
[event](engine-events.md) delivery. The engine's frame loop creates one
alongside the `Scene` and passes both to the application through `AppContext`
(`context.runtime`).

The bookkeeping, which behaviours exist, in what order, which are active, who
listens to which events and what became of each spawn request, lives in
`voxel_scene::runtime` (`Runtime`, `Driver`). The driver decides when behaviours
are created, enabled, updated, told of events and torn down; `voxel_engine`'s
runtime is the host the driver asks to act on the behaviours and the scene.

The editor never simulates and builds no runtime: no game code is loaded into
the editor process.

## Construction

```rust
pub fn new(registry: ComponentRegistry) -> Runtime;
```

The runtime does not own the scene. Every call that drives behaviours takes a
`Services` value bundling the borrowed objects it works on:

```rust
pub struct Services<'a> {
    pub scene: &'a mut Scene,
    pub assets: &'a mut AssetLibrary,
    pub input: &'a InputState,
}
```

so a behaviour can be handed the scene and the runtime together. A game running
inside `run` never builds one: the engine's `Simulation` does. `registry()`
returns the registry the runtime was created with.

## Loading

| Method | Notes |
| --- | --- |
| `fn load(&mut self, &mut Services, &SceneAsset) -> EngineResult` | Validates, realises, constructs and initialises synchronously. On failure everything created is destroyed and `error()` explains why. |
| `fn queue_scene(&mut self, &mut Services, SceneAsset) -> EngineResult` | Validates immediately and replaces the scene at the next structural boundary. Invalid input leaves the current scene running. |
| `fn unload(&mut self, &mut Services) -> EngineResult` | Tears the behaviours down, destroys the realised and spawned entities and clears the events. |
| `fn teardown(&mut self, &mut Services) -> EngineResult` | Disables and destroys every behaviour but leaves the entities. The engine calls it when the loop ends so behaviours see their own destruction. |
| `fn loaded(&self) -> bool`, `fn error(&self) -> &str` | |
| `fn diagnostics(&self) -> &[String]` | Unavailable types and unresolved references. |

`voxel_engine::load_scene(path)` reads a scene file into a `SceneAsset`.

After a teardown a realisation failure enters a reported empty state: there is
no transactional rollback of a destroyed scene.

## Spawning

| Method | Notes |
| --- | --- |
| `fn spawn(&mut self, SpawnRequest) -> SpawnToken` | Queues a prefab, its placement, its parent and its property overrides. |
| `fn spawn_result(&self, SpawnToken) -> SpawnResult` | A `SpawnResult` with `state` `Pending`, `Succeeded` or `Failed`, the new `root` handle and a failure `message`. |

`SpawnRequest` holds `prefab: AssetReference`, `name: String` (default
`"Prefab"`), `transform: Transform`, `parent: Handle` (invalid for the top
level) and `overrides: Vec<PropertyOverride>`. Removing an entity during play
goes through `Scene::queue_destroy_entity`.

Spawning is two-stage on purpose: configuration is complete before gameplay
starts. A newly spawned behaviour first updates on the following frame or step.
A request whose parent is gone by the boundary fails with
`"the spawn parent no longer exists"`, and one pending when a queued scene
replaces the current one fails with `"the scene was replaced"`.

## Frame integration

| Method | Called | Notes |
| --- | --- | --- |
| `fn fixed_update(&mut self, &mut Services, &FixedFrameInfo)` | After the application's fixed update, before `Scene::step_physics` | |
| `fn after_physics_step(&mut self, &mut Services)` | After each step | Collects and dispatches that step's contact and destruction events. |
| `fn update(&mut self, &mut Services, &FrameInfo)` | After the application's update | Refreshes activation first, so enable and disable land before updates. |
| `fn structural_boundary(&mut self, &mut Services)` | After the user interface, before transform resolution | Tears down behaviours on dying entities, flushes the destroy queue, then applies a queued scene replacement or realises the spawns. |

Each returns `EngineResult`: the failure of a behaviour. Destruction requested
from a callback is queued for the next boundary and never recursively flushed.

## Behaviour lookup

Behaviours are named by a `BehaviorId`, which grows with execution order.

| Method | Notes |
| --- | --- |
| `fn behavior_id(&self, Guid) -> Option<BehaviorId>` | The behaviour implementing a component. |
| `fn behavior_ids(&self, Handle, kind: &str) -> Vec<BehaviorId>` | Every behaviour of a component type on an entity, in execution order. |
| `fn behavior_id_on(&self, Handle, kind: &str) -> EngineResult<Option<BehaviorId>>` | `Err` when several instances exist: use the plural form or a component reference. |
| `fn behavior(&self, BehaviorId) -> Option<&dyn Behavior>`, `fn behavior_mut` | `None` while that behaviour's own callback is running. |
| `fn behavior_as<T: Behavior>(&self, BehaviorId) -> Option<&T>`, `fn behavior_as_mut` | The behaviour as its concrete type; `None` for another type. |
| `fn find_behavior(&self, Guid) -> Option<&dyn Behavior>` | |
| `fn find_behavior_on(&self, Handle, kind: &str) -> EngineResult<Option<&dyn Behavior>>` | |
| `fn find_behaviors(&self, Handle, kind: &str) -> Vec<&dyn Behavior>` | |

## Events

A behaviour subscribes itself with `BehaviorContext::subscribe_contacts`,
`subscribe_voxel_destruction` and `subscribe_animation_events`; the
subscription is scoped to that behaviour and discarded when it is destroyed.
`contacts()`, `destructions()`, `animation_events()` and
`animation_status_events()` expose the current step's or frame's buffers for
code that prefers to poll.

## Animation

`update` advances the scene's animation players and delivers their event keys
and their started and finished notifications before any behaviour's `update`, so
a behaviour reacting to an event sees the pose that fired it.
`set_animating(bool)` gates that pass and `animating()` reads it; the engine
sets it from `App::plays_animation`.

## Particles

`update` advances the scene's particle emitters after every behaviour's
`update`, so a `restart()` or `burst()` requested there shows in the same
frame. `set_playing_particles(bool)` gates that pass and `playing_particles()`
reads it; the engine sets it from `App::plays_particles`. See
[Particles](../../particles.md).

See also: [Behavior](behavior.md), [Scene realisation](scene-realization.md),
[Engine](../engine.md).
