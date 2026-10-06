# Property values

```rust
use voxel_engine::document::{PropertyType, PropertyValue};
use voxel_engine::property;
```

One self-describing value in an authored component record. The same
representation serves the inspector, the file format and the runtime, and it
carries its own type, so a value round-trips through a save even when its
component's schema is unavailable.

## `PropertyType`

`Bool`, `Int`, `Float`, `String`, `Enum`, `Vec3`, `Color`, `Rotation`,
`Transform`, `AssetRef`, `EntityRef`, `ComponentRef`, `Array`.

| Function | Notes |
| --- | --- |
| `key(self) -> &'static str` | The stable key written to files: `bool`, `int`, `float`, `string`, `enum`, `vec3`, `color`, `rotation`, `transform`, `asset`, `entity`, `component`, `array`. |
| `PropertyType::from_key(&str) -> Option<PropertyType>` | `None` for an unknown key. |

## References

| Type | Fields |
| --- | --- |
| `AssetReference` | `asset: Guid`, `last_known_path: String`. The path is a diagnostic only and never substitutes for a missing id. |
| `EntityReference` | `instances: Vec<Guid>`, `entity: Guid`. The instance chain is relative to the component's own instance context, so the same prefab instantiated twice resolves to its own entities. |

A component reference is an `EntityReference` plus the component's `Guid`.

## `PropertyValue`

| Field | Used by |
| --- | --- |
| `kind: PropertyType` | Always. |
| `boolean: bool` | `Bool` |
| `integer: i64` | `Int` |
| `number: f32` | `Float` |
| `text: String` | `String`, and the stable option key for `Enum` |
| `vector: Vec3` | `Vec3` |
| `color: Color` | `Color` (red, green, blue; no alpha) |
| `rotation: Quat` | `Rotation` |
| `transform: Transform` | `Transform` |
| `asset: AssetReference` | `AssetRef` |
| `entity: EntityReference` | `EntityRef`, `ComponentRef` |
| `component: Guid` | `ComponentRef` |
| `items: Vec<PropertyValue>` | `Array` |

`PartialEq` is derived, which is what lets an edit be compared against its
original before a history entry is pushed.

The `voxel_engine::property` module builds a value with its kind set: `boolean`,
`integer`, `float`, `text`, `option` (an enum key), `vec3`, `color`, `rotation`,
`transform`, `asset`, `entity`, `component` and `array`.
`PropertyValue::of_kind(kind)` returns a zeroed value of that kind.

`PropertyEntry` pairs a stable property key with a value.

Typed reads of a record, with a fallback when the key is missing or has another
type, are `property_of`, `property_bool`, `property_int`, `property_float`,
`property_string`, `property_vec3`, `property_color` and `property_asset` in
`voxel_stage::props`.

## Example

```rust
let mut door = ComponentRecord {
    kind: "game.door".to_owned(),
    ..ComponentRecord::default()
};
components::set_property(&mut door, "open_speed", property::float(1.5));
components::set_property(
    &mut door,
    "panel",
    property::entity(EntityReference { instances: Vec::new(), entity: panel_id }),
);
```

See also: [Component types](component-type.md),
[Entity document](entity-document.md).
