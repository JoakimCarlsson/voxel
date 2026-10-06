# Entity document

```rust
use voxel_document::{EntityDocument, EntityRecord, ComponentRecord, nodes, components};
```

The headless record model shared by [scenes and prefabs](scene-asset.md): a
flat list of entity records and prefab instance records, each with a persistent
[`Guid`](guid.md), a parent id and a sibling `order`. Position in the vectors is
storage, not hierarchy, and never identity: siblings are sequenced by `order`,
so an entity and a prefab instance interleave freely under one parent.

## Records

| Type | Fields |
| --- | --- |
| `ComponentRecord` | `id`, `kind` (the component type key), `schema_version`, `enabled`, `properties: Vec<PropertyEntry>`. Order within the entity is authored: it is the order of `EntityRecord::components`. |
| `EntityRecord` | `id`, `name`, `transform`, `parent`, `order`, `active`, `groups`, `components`, plus `find_component(kind)`. |
| `PropertyOverride` | `entity`, `component`, `property`, `value`. An unset `component` targets the entity's own `name`, `transform` or `active`. |
| `PrefabInstanceRecord` | `id`, `name`, `transform`, `parent`, `order`, `active`, `prefab: AssetReference`, `overrides`. |
| `EntityDocument` | `entities`, `instances`. |

Every spatial entity has exactly one transform, owned by the entity record. It
is shown as an inspector section, not as a removable component.

## Nodes

Entities and prefab instances are both nodes of one tree. `NodeRef` pairs a
`NodeKind` (`Entity` or `Instance`) with the node's id; `valid()` is false for the
unset reference.

| Function | Notes |
| --- | --- |
| `document.find_entity(id)`, `find_instance(id)`, `nodes::find_entity_mut`, `nodes::find_instance_mut` | Lookups by id. |
| `nodes::find_node`, `document.has_node(id)`, `nodes::is_empty` | |
| `nodes::node_order(&document)` | Depth first from the roots, each level in `order`. |
| `nodes::child_nodes`, `nodes::subtree_nodes` | |
| `document.node_parent(id)`, `nodes::node_name`, `node_transform`, `node_active` | |
| `nodes::node_global_transform` | Walks the parent chain. |
| `nodes::is_ancestor`, `document.node_depth(id)` | Cycle-safe; walks stop at `MAX_DEPTH`. |
| `nodes::set_node_name`, `set_node_transform`, `set_node_active` | Unknown nodes are ignored. |
| `nodes::set_node_parent(document, id, parent, keep_global)` | Refuses cycles and missing parents; appends to the new parent and recomputes the local transform when `keep_global`. |
| `nodes::node_sibling_index` | The node's position among its siblings. |
| `document.next_sibling_order(parent)` | The `order` that places a new node last under `parent`. |
| `nodes::set_node_sibling_index(document, id, index)` | Moves the node within its level and renumbers that level from zero. An index past the end clamps. |
| `nodes::move_node(document, id, parent, index, keep_global)` | Reparent and position in one step; refuses cycles. |
| `document.unique_node_name(wanted)` | A convenience for the editor; names are not identity. |

## Structural edits

| Function | Notes |
| --- | --- |
| `nodes::selection_roots(&document, &nodes)` | Drops nodes already covered by a selected ancestor. |
| `nodes::removed_nodes(&document, &nodes)` | A copy with those subtrees gone. |
| `nodes::extracted_nodes(&document, &nodes)` | A fragment whose roots have no parent; ids are preserved. |
| `nodes::inserted_document(&mut document, &source, parent)` | Copies a fragment in after `parent`'s existing children, regenerating every copied id and remapping the references inside the copy. Returns the new root ids (`EntityDocument::insert_fragment` is the same operation). |

References that leave the copied hierarchy keep pointing at the original, which
is correct inside one scene and reported when a prefab is extracted.

## Prefab overrides

A `PrefabInstanceRecord` carries the prefab it stands for and the property
overrides applied to it. An override names the entity and component inside the
prefab and the property on it; a component of `Guid::NONE` means the node's own
`name`, `transform` or `active`.

| Function | Notes |
| --- | --- |
| `find_override(instance, entity, component, property)` | The override for that property, or `None`. |
| `effective_entity(source, Option<&instance>)` | One prefab entity with the instance's overrides applied. `None` returns a copy of the source. An override of another type than the property is ignored. |
| `prefab.effective_document(&instance)` | The whole prefab with the instance's overrides applied, which is what realization draws and what unpacking and applying a prefab both start from. |

## Components

| Function | Notes |
| --- | --- |
| `components::make_entity(name)`, `make_component(&schema)` | New ids; component properties start at the schema defaults. |
| `components::set_property(&mut record, key, value)` | Replaces the property or appends it. |
| `components::find_component_by_id(&entity, id)` | |
| `property_bool`, `property_int`, `property_float`, `property_string`, `property_vec3`, `property_color`, `property_asset` | In `voxel_stage::props`. Typed reads with a fallback when the key is missing or has another type. |
| `components::missing_requirements(&entity, &schema, &set)` | The prerequisites to add first, nearest requirement first. |
| `components::component_dependents(&entity, kind, &set)` | What would break if that type were removed. |
| `components::can_add_component(&entity, &schema)` | Multiplicity and exclusions; `Err` holds the reason it refuses. |

## Validation

`validate_document(&document, &set)` returns a `Vec<Diagnostic>`; each has a
`severity` (`Warning` or `Error`), a `message` and the `entity` and `component`
involved. `has_errors(&diagnostics)` is the gate the runtime uses before
realising.

It reports duplicate or missing identifiers, missing parents, parent cycles,
unknown component types (a warning, because the data is preserved), schema
version mismatches, wrong property value types, unmet requirements, conflicting
combinations, and prefab instances with no prefab asset.

See also: [Scene assets](scene-asset.md), [Document files](document-file.md),
[Scene realisation](../scene/scene-realization.md).
