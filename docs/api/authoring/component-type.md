# Component types

```cpp
#include <voxel/component_type.hpp>
```

Every component type declares a stable key, a schema version, its editable
properties with defaults, and its multiplicity and dependency rules. The data
and runtime layers validate those rules, not only the inspector.

The engine registers its own types; a game registers its behaviour types from
its own executable through the same contract, and the editor imports them as
data through a [game schema](game-schema.md). No game code enters the editor
process.

## `PropertyDescriptor`

| Member | Notes |
| --- | --- |
| `std::string key` | Stable. Labels and C++ member names may change without changing it. |
| `std::string label` | Shown in the inspector. |
| `PropertyType type` | |
| `PropertyValue default_value` | Used for newly created components. |
| `std::vector<PropertyEnumOption> options` | `Enum` only; each option has a stable `key` and a `label`. |
| `PropertyType element_type` | `Array` only. |
| `std::uint32_t max_items` | `Array` bound. |
| `float minimum`, `maximum`, `step` | Numeric editing hints. |

## `ComponentTypeDescriptor`

| Member | Notes |
| --- | --- |
| `std::string key` | Stable and namespaced, such as `voxel.model` or `game.door`. |
| `std::string label` | |
| `std::string category` | Groups the type in the editor's Create menu. Empty puts it at the top level; a game's own types default to `Behaviour`. |
| `std::uint32_t schema_version` | Compared on load; a mismatch is an error, not a migration. |
| `ComponentSource source` | `Engine` or `Game`. |
| `bool allow_multiple` | Single-instance by default. |
| `bool removable` | |
| `std::vector<std::string> required_types` | Prerequisites on the same entity. |
| `std::vector<std::string> conflicting_types` | Combinations that are rejected. |
| `std::vector<PropertyDescriptor> properties` | |
| `const PropertyDescriptor* find_property(std::string_view key) const noexcept` | |

## `ComponentRegistry`

Move-only, with a pimpl.

| Method | Notes |
| --- | --- |
| `void add(ComponentTypeDescriptor type)` | Data only: editable, but with no runtime realisation. |
| `void add(ComponentTypeDescriptor type, std::unique_ptr<ComponentAdapter> adapter)` | An engine component with a [runtime adapter](component-adapter.md). |
| `void add_behavior(ComponentTypeDescriptor type, BehaviorFactory factory)` | A game [behaviour](../scene/behavior.md); the source is forced to `Game`. |
| `const ComponentTypeDescriptor* find(std::string_view key) const noexcept` | |
| `const ComponentAdapter* adapter(std::string_view key) const noexcept` | |
| `const BehaviorFactory* behavior_factory(std::string_view key) const noexcept` | |
| `std::span<const ComponentTypeDescriptor> types() const noexcept` | Registration order. |
| `void remove_source(ComponentSource source)` | Drops every type from that source; how the editor replaces an imported game schema. |
| `std::string fingerprint() const` | A stable hash of every key, version, property and enum option. Presentation - labels and the category - is excluded, so renaming a menu entry never makes a built schema stale. |

Adding a type whose key is already registered replaces its descriptor and
keeps the existing adapter or factory unless a new one is supplied.

| Function | Notes |
| --- | --- |
| `ComponentRegistry& component_registry()` | The process-wide registry, with the built-in types already registered. A game adds its behaviours to it before `run`. |
| `void register_builtin_component_types(ComponentRegistry& registry)` | Registers the built-in types. Their descriptors are the Rust table in `crates/voxel_document/src/builtin_schema.rs`; C++ attaches the runtime adapter to each by key. |

## Built-in keys

`component_keys::voxel_model`, `voxel_body`, `camera`, `directional_light`,
`point_light`, `spot_light`, `audio_source`, `audio_listener`, `audio_zone`,
`animation_player`, `particle_emitter`, and the interface types `ui_panel`,
`ui_label`, `ui_texture_rect`, `ui_progress_bar`, `ui_slider`, `ui_button`,
`ui_check_box`, `ui_line_edit`, `ui_box_container`, `ui_margin_container`,
`ui_center_container`, `ui_grid_container`, `ui_panel_container`,
`ui_scroll_container` and `ui_tab_container`. `voxel_body` requires
`voxel_model`; the three light types exclude each other, and so do the
interface types, since an entity is one control.
`component_categories::user_interface` is the `Interface` category those types
share.

| Function | Notes |
| --- | --- |
| `bool is_ui_component(const ComponentRegistry&, std::string_view type) noexcept` | Whether the registered type belongs to the interface category. |
| `bool is_ui_container(std::string_view type) noexcept` | Whether the key is one of the container types. |

## Example

```cpp
voxel::ComponentTypeDescriptor type;
type.key = "game.door";
type.label = "Door";

voxel::PropertyDescriptor speed;
speed.key = "open_speed";
speed.type = voxel::PropertyType::Float;
speed.default_value = voxel::make_float(1.5F);
type.properties.push_back(std::move(speed));

voxel::component_registry().add_behavior(
    std::move(type), [] { return std::make_unique<Door>(); });
```

See also: [Component adapter](component-adapter.md),
[Entity document](entity-document.md), [Game schema](game-schema.md).
