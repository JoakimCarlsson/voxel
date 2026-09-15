# Property values

```cpp
#include <voxel/property.hpp>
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
| `std::string_view property_type_key(PropertyType type) noexcept` | The stable key written to files: `bool`, `int`, `float`, `string`, `enum`, `vec3`, `color`, `rotation`, `transform`, `asset`, `entity`, `component`, `array`. |
| `PropertyType property_type_from_key(std::string_view key)` | Throws `std::runtime_error` for an unknown key. |

## References

| Type | Members |
| --- | --- |
| `AssetReference` | `Guid asset`, `std::string last_known_path`. The path is a diagnostic only and never substitutes for a missing id. |
| `EntityReference` | `std::vector<Guid> instances`, `Guid entity`. The instance chain is relative to the component's own instance context, so the same prefab instantiated twice resolves to its own entities. |

A component reference is an `EntityReference` plus the component's `Guid`.

## `PropertyValue`

| Member | Used by |
| --- | --- |
| `PropertyType type` | Always. |
| `bool boolean` | `Bool` |
| `std::int64_t integer` | `Int` |
| `float number` | `Float` |
| `std::string text` | `String`, and the stable option key for `Enum` |
| `Vec3 vector` | `Vec3` |
| `Color color` | `Color` |
| `Quat rotation` | `Rotation` |
| `Transform transform` | `Transform` |
| `AssetReference asset` | `AssetRef` |
| `EntityReference entity` | `EntityRef`, `ComponentRef` |
| `Guid component` | `ComponentRef` |
| `std::vector<PropertyValue> items` | `Array` |

`operator==` is defaulted, which is what lets an edit be compared against its
original before a history entry is pushed.

The `make_*` helpers build a value with its type set:
`make_bool`, `make_int`, `make_float`, `make_string`, `make_enum`,
`make_vec3`, `make_color`, `make_rotation`, `make_transform`,
`make_asset_ref`, `make_entity_ref`, `make_component_ref`, `make_array`.
`default_value_of(PropertyType)` returns a zeroed value of that type.

`PropertyEntry` pairs a stable property key with a value.

## Example

```cpp
voxel::ComponentRecord door;
door.type = "game.door";
door.set("open_speed", voxel::make_float(1.5F));
door.set("panel", voxel::make_entity_ref(voxel::EntityReference{{}, panel_id}));
```

See also: [Component types](component-type.md),
[Entity document](entity-document.md).
