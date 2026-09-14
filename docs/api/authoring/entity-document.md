# Entity document

```cpp
#include <voxel/entity_document.hpp>
```

The headless record model shared by [scenes and prefabs](scene-asset.md): a
flat list of entity records and prefab instance records, each with a persistent
[`Guid`](guid.md) and a parent id. Order in the vectors is storage, not
hierarchy, and never identity.

## Records

| Type | Members |
| --- | --- |
| `ComponentRecord` | `id`, `type`, `schema_version`, `enabled`, `properties`, plus `find(key)` and `set(key, value)`. |
| `EntityRecord` | `id`, `name`, `transform`, `parent`, `active`, `groups`, `components`, plus `find_component(type)`. |
| `PropertyOverride` | `entity`, `component`, `property`, `value`. An invalid `component` targets the entity's own `name`, `transform` or `active`. |
| `PrefabInstanceRecord` | `id`, `name`, `transform`, `parent`, `active`, `prefab`, `overrides`. |
| `EntityDocument` | `entities`, `instances`, `empty()`. |

Every spatial entity has exactly one transform, owned by the entity record. It
is shown as an inspector section, not as a removable component.

## Nodes

Entities and prefab instances are both nodes of one tree. `NodeRef` pairs a
`NodeKind` (`Entity` or `Instance`) with the node's id.

| Function | Notes |
| --- | --- |
| `find_entity`, `find_instance`, `find_component` | Const and mutable lookups by id. |
| `find_node`, `has_node` | |
| `node_order(document)` | Depth first from the roots: entities before instances at each level. |
| `child_nodes`, `subtree_nodes` | |
| `node_parent`, `node_name`, `node_transform`, `node_active` | |
| `node_global_transform` | Walks the parent chain. |
| `is_ancestor`, `node_depth` | Cycle-safe. |
| `set_node_name`, `set_node_transform`, `set_node_active` | |
| `set_node_parent(document, id, parent, keep_global)` | Refuses cycles and missing parents; recomputes the local transform when `keep_global`. |
| `unique_node_name(document, wanted)` | A convenience for the editor; names are not identity. |

## Structural edits

| Function | Notes |
| --- | --- |
| `selection_roots(document, nodes)` | Drops nodes already covered by a selected ancestor. |
| `removed_nodes(document, nodes)` | A copy with those subtrees gone. |
| `extracted_nodes(document, nodes)` | A fragment whose roots have no parent; ids are preserved. |
| `inserted_document(document, source, parent)` | Copies a fragment in under `parent`, regenerating every copied id and remapping the references inside the copy. Returns the new root ids. |

References that leave the copied hierarchy keep pointing at the original, which
is correct inside one scene and reported when a prefab is extracted.

## Components

| Function | Notes |
| --- | --- |
| `make_entity(name)`, `make_component(type)` | New ids; component properties start at the registered defaults. |
| `property_bool`, `property_int`, `property_float`, `property_string`, `property_vec3`, `property_color`, `property_asset`, `property_entity` | Typed reads with a fallback when the key is missing or has another type. |
| `missing_requirements(entity, type, registry)` | The prerequisites to add first, deepest last. |
| `component_dependents(entity, type, registry)` | What would break if that type were removed. |
| `can_add_component(entity, type, reason)` | Multiplicity and exclusions; fills `reason` when it refuses. |

## Validation

`validate_document(document, registry)` returns `DocumentDiagnostic`s with a
`severity`, a `message` and the `entity` and `component` involved.
`has_errors(diagnostics)` is the gate the runtime uses before realising.

It reports duplicate or missing identifiers, missing parents, parent cycles,
unknown component types (a warning, because the data is preserved), schema
version mismatches, wrong property value types, unmet requirements, conflicting
combinations, and prefab instances with no prefab asset.

See also: [Scene assets](scene-asset.md), [Document files](document-file.md),
[Scene realisation](../scene/scene-realization.md).
