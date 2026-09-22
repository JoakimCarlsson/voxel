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

} // namespace component_keys

} // namespace voxel
