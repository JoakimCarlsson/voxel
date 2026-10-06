# Component adapter

```rust
use voxel_stage::{ComponentAdapter, Context, Target, adapter_for};
```

How one engine component type becomes runtime state. The adapter chosen for a
type key is what makes a component realisable, so
[realisation](../scene/scene-realization.md) and the editor preview carry no
per-type switches.

A component type with no adapter is authored data: the runtime treats it as a
[behaviour](../scene/behavior.md) record and looks for a factory instead.
`adapter_for(registry, key)` is the single place the keys are matched: it knows
the engine's own types (model, body, camera, the three lights, audio source,
listener and zone, animation player, particle emitter and the interface types)
and returns `None` for everything else, including every game type. A game
therefore adds behaviours, not adapters.

## `Context` and `Target`

| Type | Field | Notes |
| --- | --- | --- |
| `Context` | `assets: &mut AssetLibrary` | |
| | `registry: &Registry` | The component types, for sibling and requirement lookups. |
| `Target` | `entity: Handle` | The owning entity of the stage, already created. |
| | `owner: &EntityRecord` | The whole record, so an adapter can see its siblings. |
| | `record: &ComponentRecord` | With prefab overrides already applied. |

## `ComponentAdapter`

| Method | Notes |
| --- | --- |
| `create(&self, &mut Stage, &mut Context, Target) -> Result<(), StageError>` | Creates the runtime object. A failure is reported as the realization's error. |
| `apply(&self, &mut Stage, &mut Context, Target) -> Result<(), StageError>` | Pushes changed property values onto an existing runtime object. Used by the editor preview for live edits. |
| `remove(&self, &mut Stage, Handle)` | |
| `local_bounds(&self, &mut AssetLibrary, &ComponentRecord) -> Option<Aabb>` | Optional. Used for picking, framing and selection boxes. Returns `None` by default. |

`voxel.model` and `voxel.body` cooperate through `owner`: with a body present the
model adapter creates nothing, because the body owns the one grid; without it
the model owns a bare grid.

See also: [Component types](component-type.md),
[Scene realisation](../scene/scene-realization.md).
