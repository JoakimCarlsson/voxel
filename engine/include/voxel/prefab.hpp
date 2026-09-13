#pragma once

#include <cstdint>
#include <span>
#include <string>
#include <string_view>
#include <vector>
#include <voxel/camera.hpp>
#include <voxel/math.hpp>
#include <voxel/vox_model.hpp>

namespace voxel {

enum class PrefabNodeKind : std::uint8_t {
    Group,
    Vox,
    Light,
    Location,
    Instance,
    Camera,
};

enum class PrefabBodyKind : std::uint8_t { None, Static, Dynamic };

enum class PrefabLightKind : std::uint8_t { Directional, Point, Spot };

struct PrefabVox {
    std::string file;
    std::string object;
    PrefabBodyKind body{PrefabBodyKind::None};
    std::int32_t anchor_below{-1};

    [[nodiscard]] bool operator==(const PrefabVox&) const noexcept = default;
};

struct PrefabLight {
    PrefabLightKind kind{PrefabLightKind::Point};
    Color color{1.0F, 1.0F, 1.0F};
    float energy{1.0F};
    float range{5.0F};
    float spot_angle_degrees{45.0F};
    float spot_angle_blend{0.15F};
    float size{};
    float angular_size{1.0F};
    bool shadow{true};

    [[nodiscard]] bool operator==(const PrefabLight& other) const noexcept {
        return kind == other.kind && color.r == other.color.r &&
               color.g == other.color.g && color.b == other.color.b &&
               energy == other.energy && range == other.range &&
               spot_angle_degrees == other.spot_angle_degrees &&
               spot_angle_blend == other.spot_angle_blend &&
               size == other.size && angular_size == other.angular_size &&
               shadow == other.shadow;
    }
};

struct PrefabCamera {
    ProjectionMode mode{ProjectionMode::Perspective};
    KeepAspect keep_aspect{KeepAspect::Height};
    float fov_degrees{75.0F};
    float size{1.0F};
    float z_near{0.05F};
    float z_far{4000.0F};
    float h_offset{};
    float v_offset{};
    bool current{};

    [[nodiscard]] bool operator==(const PrefabCamera&) const noexcept = default;
};

struct PrefabNode {
    std::string name;
    Transform transform{};
    std::int32_t parent{-1};
    PrefabNodeKind kind{PrefabNodeKind::Group};
    PrefabVox vox{};
    PrefabLight light{};
    PrefabCamera camera{};
    std::string instance;

    [[nodiscard]] bool operator==(const PrefabNode&) const noexcept = default;
};

class Prefab final {
  public:
    Prefab() = default;

    [[nodiscard]] std::span<const PrefabNode> nodes() const noexcept {
        return nodes_;
    }
    [[nodiscard]] std::int32_t find(std::string_view name) const noexcept;
    [[nodiscard]] bool empty() const noexcept {
        return nodes_.empty();
    }

    std::int32_t add_node(PrefabNode node);
    void set_node(std::int32_t index, PrefabNode node);
    void clear() noexcept;

    [[nodiscard]] bool operator==(const Prefab&) const noexcept = default;

  private:
    std::vector<PrefabNode> nodes_;
};

[[nodiscard]] Prefab prefab_from_vox(const VoxModel& model,
                                     std::string_view file);

} // namespace voxel
