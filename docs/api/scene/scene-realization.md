# Scene realisation

```rust
use voxel_stage::{
    Context, Realization, RealizeConfig, default_config, destroy_realization, realize_document,
    realize_scene, sync_node,
};
```

Turns [authored records](../authoring/entity-document.md) into runtime objects
through the typed [`Scene`](scene.md) API. It is the single path used by both
the editor preview and the game, so the two can never drift. The walk itself,
the order in which entities, groups, activation and components are made, is
`voxel_scene::realize_document` and `realize_scene`; `voxel_stage` is the host
that performs each step on the scene.

## Context

```rust
pub struct Context<'a> {
    pub assets: &'a mut AssetLibrary,
    pub registry: &'a Registry,
}
```

The library prefabs and assets are loaded from, and the schema registry (from
`ComponentRegistry::schemas()`) that decides whether a component type is
available and whether a [component adapter](../authoring/component-adapter.md)
realises it.

## Configuration

| `RealizeConfig` member | Notes |
| --- | --- |
| `name: String` | Name of the created root entity. |
| `transform: Transform` | Placement of that root. |
| `parent: Handle` | |
| `create_root: bool` | False loads a document directly under `parent`, which is what a scene does. |
| `activate_camera: bool` | Honours a camera component's `current` flag. |

`default_config()` gives a root named `"Prefab"` at the identity transform, with
no parent and no camera made current.

## Result

| `Realization` member | Notes |
| --- | --- |
| `root: Handle` | Invalid when `create_root` was false. |
| `entities: Vec<RealizedEntity>` | Each carries the `instances` chain, the authored `entity` id and the `handle`. |
| `behaviors: Vec<RealizedBehavior>` | Component records with no adapter, for the [runtime](scene-runtime.md) to construct. Each carries its entity as `RealizedEntity` does, plus the `record`. |
| `cameras: Vec<Handle>` | |
| `diagnostics: Vec<String>` | Unavailable component types and unresolved references. |

| `Realization` method | Notes |
| --- | --- |
| `realized_entity(&self, instances: &[Guid], entity: Guid) -> Option<Handle>` | |
| `entity_for(&self, node: Guid) -> Option<Handle>` | The entity of a node of the top level document. |
| `node_for(&self, entity: Handle) -> Option<Guid>` | The node an entity belongs to: its own record, or the outermost prefab instance it is inside. |
| `resolve_entity_reference(&self, context: &[Guid], &EntityReference) -> Option<Handle>` | Appends the reference's own chain to the context chain, so two instances of one prefab resolve to their own entities. |

## Functions

| Function | Notes |
| --- | --- |
| `fn realize_document(&mut Stage, &mut Context, &EntityDocument, &RealizeConfig) -> Result<Realization, StageError>` | Creates entities in tree order, applies groups and activation, creates components through registered adapters, then realises prefab instances recursively with their overrides applied. |
| `fn realize_scene(&mut Stage, &mut Context, &SceneAsset) -> Result<Realization, StageError>` | Applies the scene's environment, acoustics, physics and destruction settings (`Stage::apply_scene_settings`) and starting camera, then realises its document with no root. |
| `fn destroy_realization(&mut Stage, &Realization)` | Destroys the root, or every top-level entity when there is none. |
| `fn sync_node(&mut Stage, &mut Context, &Realization, &EntityDocument, node: Guid) -> Result<(), StageError>` | Brings an entity in step with its edited record, name, transform, activity and components through their adapters, without rebuilding anything. This is how the editor keeps its preview live. |

Every entity created by one call is tracked. If an asset is missing or a
component fails, the whole operation is rolled back and the error is returned:
the scene is left exactly as it was.

## Voxel ownership transitions

| Function | Notes |
| --- | --- |
| `Stage::attach_voxel_body(&mut self, entity: Handle, BodyKind, anchor_below: i32, anchor_sides: bool) -> Result<(), StageError>` | Copies the cells and palette of an existing bare grid into the body's grid and destroys the old one. |
| `Stage::detach_voxel_body(&mut self, entity: Handle) -> Result<(), StageError>` | The reverse. |

No transition creates a second grid, and neither promises stable backend
handles across the change.

See also: [Scene runtime](scene-runtime.md),
[Component adapter](../authoring/component-adapter.md).
