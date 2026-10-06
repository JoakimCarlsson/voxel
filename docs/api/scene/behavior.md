# Behavior

```rust
use voxel_engine::{Behavior, BehaviorContext};
```

A gameplay component written in Rust, supplied by the game and created by the
[`Runtime`](scene-runtime.md) from a factory registered in the
`ComponentRegistry`. Its authored properties and references are applied before
it is initialised, so initialisation always sees a complete hierarchy.

`Behavior` is a trait with a default, empty implementation of every callback:
implement the ones the component needs. Every callback receives a
`&mut BehaviorContext` and returns `EngineResult`; an `Err` stops what the
runtime was doing. While a scene loads or a spawn is realised the failure rolls
that load or spawn back and its message is reported by `Runtime::error` or
`Runtime::spawn_result`; from an update it ends the frame loop and is the
reason `run` fails.

## Lifecycle

```text
construct -> apply properties -> resolve references -> validate batch
          -> initialize (once) -> enable/disable follow activation
          -> fixed_update / update while initialised and enabled
          -> disable -> destroy
```

Constructors have no scene side effects. Initialisation does not imply that
another behaviour has initialised; cross-object work begins after the batch
barrier, which is why a typed lookup belongs in `initialize` and a call to the
result belongs in an update.

## Callbacks

| Method | Notes |
| --- | --- |
| `fn apply_property(&mut self, ctx, key: &str, value: &PropertyValue)` | Every non-reference property. |
| `fn apply_entity(&mut self, ctx, key: &str, target: Handle)` | An entity reference, already resolved. Invalid when it could not be resolved. |
| `fn apply_component(&mut self, ctx, key: &str, owner: Handle, component: Guid)` | A component reference; look the behaviour up in `initialize`. |
| `fn validate(&self, ctx)` | Returning `Err` rolls the whole batch back with that message. |
| `fn initialize(&mut self, ctx)` | Called once, in entity handle order then component order. |
| `fn enable(&mut self, ctx)`, `fn disable(&mut self, ctx)` | Follow effective entity activation and the behaviour's own enabled flag. |
| `fn fixed_update(&mut self, ctx, frame: &FixedFrameInfo)` | Inside the simulation gate, before physics steps. |
| `fn update(&mut self, ctx, frame: &FrameInfo)` | Once per rendered frame. |
| `fn contact(&mut self, ctx, event: &ContactEvent)` | Delivered only after `subscribe_contacts`. |
| `fn voxel_destruction(&mut self, ctx, event: &VoxelDestructionEvent)` | Delivered only after `subscribe_voxel_destruction`. |
| `fn animation_event(&mut self, ctx, event: &AnimationEvent)` | Delivered only after `subscribe_animation_events`, before that frame's `update`. |
| `fn animation_status(&mut self, ctx, event: &AnimationStatusEvent)` | The same subscription; a clip started or finished. |
| `fn destroy(&mut self, ctx)` | The behaviour's own components are still readable; references to other objects must be checked. |

`ctx` is `&mut BehaviorContext<'_>` in every signature above. The trait requires
`Any`, so a behaviour must be `'static`, which is what lets
`Runtime::behavior_as::<T>` downcast it.

## `BehaviorContext`

| Member | Notes |
| --- | --- |
| `scene: &mut Scene` | The [scene](scene.md) the behaviour is part of. |
| `runtime: &mut Runtime` | The runtime that owns the other behaviours: spawns, scene transitions, lookups. |
| `assets: &mut AssetLibrary` | The project's assets. |
| `input: &InputState` | The input state of the frame. |
| `fn id(&self) -> BehaviorId` | The behaviour's identity for as long as it lives. |
| `fn entity(&self) -> Handle` | The entity the behaviour is on. |
| `fn component_id(&self) -> Guid` | The identifier of the component it implements. |
| `fn enabled(&self) -> bool`, `fn set_enabled(&mut self, bool)` | Whether the behaviour asks to be enabled; it runs only while its entity is also active in the hierarchy. A change lands at the next activation refresh. |
| `fn subscribe_contacts(&mut self)` | Scopes a subscription to this behaviour; repeating it has no further effect. It is discarded when the behaviour is destroyed. |
| `fn subscribe_voxel_destruction(&mut self)` | As above. |
| `fn subscribe_animation_events(&mut self)` | As above, for animation events and status changes. |

The behaviour being called is not among the runtime's behaviours while its
callback runs, so a lookup of it through `ctx.runtime` finds nothing. Use
`ctx.entity()` and the scene for its own state.

## Example

```rust
use voxel_engine::prelude::*;

#[derive(Default)]
struct Door {
    speed: f32,
    panel: Handle,
}

impl Behavior for Door {
    fn apply_property(
        &mut self,
        _ctx: &mut BehaviorContext<'_>,
        key: &str,
        value: &PropertyValue,
    ) -> EngineResult {
        if key == "open_speed" {
            self.speed = value.number;
        }
        Ok(())
    }

    fn apply_entity(
        &mut self,
        _ctx: &mut BehaviorContext<'_>,
        key: &str,
        target: Handle,
    ) -> EngineResult {
        if key == "panel" {
            self.panel = target;
        }
        Ok(())
    }

    fn validate(&self, _ctx: &mut BehaviorContext<'_>) -> EngineResult {
        if self.panel.is_valid() {
            Ok(())
        } else {
            Err(EngineError::new("the door has no panel"))
        }
    }

    fn update(&mut self, ctx: &mut BehaviorContext<'_>, frame: &FrameInfo) -> EngineResult {
        if !ctx.scene.has_entity(self.panel) {
            return Ok(());
        }
        let distance = self.speed * frame.delta_seconds;
        let _ = distance;
        Ok(())
    }
}
```

## Registering a behaviour

A game registers its component types in explicit code, so no behaviour
registers itself as a side effect of being linked. Each behaviour module
declares a schema and a factory and the game's `main` registers them:

```rust
fn schema() -> ComponentSchema {
    ComponentSchema {
        key: "game.door".to_owned(),
        label: "Door".to_owned(),
        properties: vec![PropertySchema {
            key: "open_speed".to_owned(),
            label: "Open speed".to_owned(),
            default_value: property::float(1.5),
            ..PropertySchema::default()
        }],
        ..ComponentSchema::default()
    }
}

pub fn register(registry: &mut ComponentRegistry) {
    registry.add_behavior(schema(), || Box::new(Door::default()));
}
```

`ComponentRegistry::add_behavior(schema, factory)` takes a `ComponentSchema`
and a `Fn() -> Box<dyn Behavior>`, marks the type as the game's own, and
replaces any type with the same key. The `voxel_engine::property` module has
the constructors for default values: `boolean`, `integer`, `float`, `text`,
`option`, `vec3`, `color`, `rotation`, `transform` and `asset`. The editor's
**New Behaviour** and `voxel behavior new` scaffold a module from the project
template and add it to `behaviors::register_all`, so adding a component to a
project is one file and a build. A game exports its schema for the editor with
`export_schema_if_requested`; see [Game schema](../authoring/game-schema.md).

See also: [Scene runtime](scene-runtime.md),
[Component types](../authoring/component-type.md),
[Game schema](../authoring/game-schema.md), [Engine events](engine-events.md), [Project](../project.md).
