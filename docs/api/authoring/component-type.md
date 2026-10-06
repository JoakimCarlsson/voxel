# Component types

```rust
use voxel_engine::document::{ComponentSchema, PropertySchema, PropertyType, ComponentSource};
use voxel_engine::ComponentRegistry;
```

Every component type declares a stable key, a schema version, its editable
properties with defaults, and its multiplicity and dependency rules. The data
and runtime layers validate those rules, not only the inspector.

The engine registers its own types; a game registers its behaviour types from
its own executable through the same contract, and the editor imports them as
data through a [game schema](game-schema.md). No game code enters the editor
process.

## `PropertySchema`

| Field | Notes |
| --- | --- |
| `key: String` | Stable. Labels and Rust field names may change without changing it. |
| `label: String` | Shown in the inspector. |
| `kind: PropertyType` | |
| `default_value: PropertyValue` | Used for newly created components. |
| `options: Vec<EnumOption>` | `Enum` only; each option has a stable `key` and a `label`. |
| `element_type: PropertyType` | `Array` only. |
| `max_items: u32` | `Array` bound. |
| `minimum`, `maximum`, `step: f32` | Numeric editing hints. |

## `ComponentSchema`

| Field | Notes |
| --- | --- |
| `key: String` | Stable and namespaced, such as `voxel.model` or `game.door`. |
| `label: String` | |
| `category: String` | Groups the type in the editor's Create menu. Empty puts it at the top level; a game's own types default to `Behaviour`. |
| `schema_version: u32` | Compared on load; a mismatch is an error, not a migration. |
| `source: ComponentSource` | `Engine` or `Game`. |
| `allow_multiple: bool` | Single-instance by default. |
| `removable: bool` | |
| `required_types: Vec<String>` | Prerequisites on the same entity. |
| `conflicting_types: Vec<String>` | Combinations that are rejected. |
| `properties: Vec<PropertySchema>` | |

`find_property(key)` looks one up.

## `Registry` and `ComponentRegistry`

`voxel_document::Registry` holds schemas in registration order; `SchemaSet` is
the same list as the plain value documents are validated against.
`ComponentRegistry` (`voxel_engine`) wraps a `Registry` and adds the behaviour
factories. A game builds one in its own `main`, passes it to `run`, and the engine
reads it; nothing registers itself as a side effect of being linked.

| Method | Notes |
| --- | --- |
| `ComponentRegistry::new()` | Holds the engine's built-in types and no behaviours. |
| `add_behavior(schema, factory)` | A game [behaviour](../scene/behavior.md); the source is forced to `Game`. `factory` is `Fn() -> Box<dyn Behavior>`. |
| `find(key) -> Option<&ComponentSchema>` | |
| `factory(key) -> Option<&BehaviorFactory>` | `None` for a type no behaviour implements. |
| `schemas() -> &Registry` | `types()` lists them in registration order; `find`, `schema_set`, `is_ui_component` and `is_ui_container` read them. |
| `fingerprint() -> String` | A stable hash of every key, version, property kind and enum option. Presentation (labels and the category) is excluded, so renaming a menu entry never makes a built schema stale. |

`Registry::add(schema)` replaces the description of a type whose key is already
registered, in place. `Registry::remove_source(source)` drops every type from
that source, and `apply_game_schema(&GameSchema)` replaces the game types with a
schema's; that is how the editor replaces an imported game schema.
`Registry::builtin()` holds the engine types and `Registry::empty()` none. The
engine's descriptors are the Rust table in
`crates/voxel_document/src/builtin_schema.rs`, and the runtime adapter of each is
chosen by key in [`adapter_for`](component-adapter.md).

## Built-in keys

The constants in `voxel_document::builtin_schema`: `VOXEL_MODEL`, `VOXEL_BODY`,
`CAMERA`, `DIRECTIONAL_LIGHT`, `POINT_LIGHT`, `SPOT_LIGHT`, `AUDIO_SOURCE`,
`AUDIO_LISTENER`, `AUDIO_ZONE`, `ANIMATION_PLAYER`, `PARTICLE_EMITTER`, and the
interface types `UI_PANEL`, `UI_LABEL`, `UI_TEXTURE_RECT`, `UI_PROGRESS_BAR`,
`UI_SLIDER`, `UI_BUTTON`, `UI_CHECK_BOX`, `UI_LINE_EDIT`, `UI_BOX_CONTAINER`,
`UI_MARGIN_CONTAINER`, `UI_CENTER_CONTAINER`, `UI_GRID_CONTAINER`,
`UI_PANEL_CONTAINER`, `UI_SCROLL_CONTAINER` and `UI_TAB_CONTAINER`. Each value is
`voxel.` plus the lower-case name. `VOXEL_BODY` requires `VOXEL_MODEL`; the three
light types exclude each other, and so do the interface types, since an entity
is one control. `USER_INTERFACE_CATEGORY` (`Interface`) is the category those
types share.

| Function | Notes |
| --- | --- |
| `Registry::is_ui_component(key) -> bool` | Whether the registered type belongs to the interface category. |
| `builtin_schema::is_ui_container(key) -> bool` | Whether the key is one of the container types. |

## Example

```rust
let mut door = ComponentSchema {
    key: "game.door".to_owned(),
    label: "Door".to_owned(),
    ..ComponentSchema::default()
};
door.properties.push(PropertySchema {
    key: "open_speed".to_owned(),
    label: "Open speed".to_owned(),
    kind: PropertyType::Float,
    default_value: property::float(1.5),
    ..PropertySchema::default()
});

let mut registry = ComponentRegistry::new();
registry.add_behavior(door, || Box::new(Door::default()));
```

See also: [Component adapter](component-adapter.md),
[Entity document](entity-document.md), [Game schema](game-schema.md).
