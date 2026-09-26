#pragma once

#include <cstdint>
#include <functional>
#include <memory>
#include <span>
#include <string>
#include <string_view>
#include <vector>
#include <voxel/property.hpp>

namespace voxel {

class Behavior;
class ComponentAdapter;

using BehaviorFactory = std::function<std::unique_ptr<Behavior>()>;

enum class ComponentSource : std::uint8_t { Engine, Game };

struct PropertyEnumOption {
    std::string key;
    std::string label;
};

struct PropertyDescriptor {
    std::string key;
    std::string label;
    PropertyType type{PropertyType::Float};
    PropertyValue default_value{};
    std::vector<PropertyEnumOption> options;
    PropertyType element_type{PropertyType::Float};
    std::uint32_t max_items{};
    float minimum{};
    float maximum{};
    float step{0.01F};
};

struct ComponentTypeDescriptor {
    std::string key;
    std::string label;
    std::string category;
    std::uint32_t schema_version{1};
    ComponentSource source{ComponentSource::Engine};
    bool allow_multiple{false};
    bool removable{true};
    std::vector<std::string> required_types;
    std::vector<std::string> conflicting_types;
    std::vector<PropertyDescriptor> properties;

    [[nodiscard]] const PropertyDescriptor*
    find_property(std::string_view key) const noexcept;
};

class ComponentRegistry final {
  public:
    ComponentRegistry();
    ~ComponentRegistry();

    ComponentRegistry(ComponentRegistry&&) noexcept;
    ComponentRegistry& operator=(ComponentRegistry&&) noexcept;
    ComponentRegistry(const ComponentRegistry&) = delete;
    ComponentRegistry& operator=(const ComponentRegistry&) = delete;

    void add(ComponentTypeDescriptor type);
    void add(ComponentTypeDescriptor type,
             std::unique_ptr<ComponentAdapter> adapter);
    void add_behavior(ComponentTypeDescriptor type, BehaviorFactory factory);

    [[nodiscard]] const ComponentTypeDescriptor*
    find(std::string_view key) const noexcept;
    [[nodiscard]] const ComponentAdapter*
    adapter(std::string_view key) const noexcept;
    [[nodiscard]] const BehaviorFactory*
    behavior_factory(std::string_view key) const noexcept;
    [[nodiscard]] std::span<const ComponentTypeDescriptor>
    types() const noexcept;

    void remove_source(ComponentSource source);
    [[nodiscard]] std::string fingerprint() const;

  private:
    struct Impl;
    std::unique_ptr<Impl> impl_;
};

[[nodiscard]] ComponentRegistry& component_registry();
void register_builtin_component_types(ComponentRegistry& registry);

namespace component_keys {

inline constexpr std::string_view voxel_model = "voxel.model";
inline constexpr std::string_view voxel_body = "voxel.body";
inline constexpr std::string_view camera = "voxel.camera";
inline constexpr std::string_view directional_light = "voxel.directional_light";
inline constexpr std::string_view point_light = "voxel.point_light";
inline constexpr std::string_view spot_light = "voxel.spot_light";
inline constexpr std::string_view audio_source = "voxel.audio_source";
inline constexpr std::string_view audio_listener = "voxel.audio_listener";
inline constexpr std::string_view audio_zone = "voxel.audio_zone";
inline constexpr std::string_view animation_player = "voxel.animation_player";
inline constexpr std::string_view particle_emitter = "voxel.particle_emitter";
inline constexpr std::string_view ui_panel = "voxel.ui_panel";
inline constexpr std::string_view ui_label = "voxel.ui_label";
inline constexpr std::string_view ui_texture_rect = "voxel.ui_texture_rect";
inline constexpr std::string_view ui_progress_bar = "voxel.ui_progress_bar";
inline constexpr std::string_view ui_slider = "voxel.ui_slider";
inline constexpr std::string_view ui_button = "voxel.ui_button";
inline constexpr std::string_view ui_check_box = "voxel.ui_check_box";
inline constexpr std::string_view ui_line_edit = "voxel.ui_line_edit";
inline constexpr std::string_view ui_box_container = "voxel.ui_box_container";
inline constexpr std::string_view ui_margin_container =
    "voxel.ui_margin_container";
inline constexpr std::string_view ui_center_container =
    "voxel.ui_center_container";
inline constexpr std::string_view ui_grid_container = "voxel.ui_grid_container";
inline constexpr std::string_view ui_panel_container =
    "voxel.ui_panel_container";
inline constexpr std::string_view ui_scroll_container =
    "voxel.ui_scroll_container";
inline constexpr std::string_view ui_tab_container = "voxel.ui_tab_container";

} // namespace component_keys

namespace component_categories {

inline constexpr std::string_view user_interface = "Interface";

} // namespace component_categories

[[nodiscard]] bool is_ui_component(const ComponentRegistry& registry,
                                   std::string_view type) noexcept;
[[nodiscard]] bool is_ui_container(std::string_view type) noexcept;

} // namespace voxel
