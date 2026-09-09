#pragma once

#include <cstddef>
#include <cstdint>
#include <span>
#include <string>
#include <string_view>
#include <vector>
#include <voxel/handle.hpp>
#include <voxel/math.hpp>

namespace voxel {

struct TransformStats {
    std::size_t dirty{};
    std::uint64_t invalidated{};
    std::uint64_t resolved{};
    std::uint64_t synchronized{};
    std::size_t interpolated{};
};

struct EntityConfig {
    std::string name;
    Transform transform{};
    EntityHandle parent{};
    bool active{true};
};

class Entity final {
  public:
    explicit Entity(EntityConfig config);

    [[nodiscard]] std::string_view name() const noexcept;
    [[nodiscard]] const Transform& transform() const noexcept;
    [[nodiscard]] EntityHandle parent() const noexcept;
    [[nodiscard]] std::span<const EntityHandle> children() const noexcept;
    [[nodiscard]] bool active() const noexcept;
    [[nodiscard]] bool active_in_hierarchy() const noexcept;
    [[nodiscard]] std::span<const std::string> groups() const noexcept;

  private:
    friend class Scene;

    std::string name_;
    Transform transform_{};
    EntityHandle parent_{};
    std::vector<EntityHandle> children_;
    std::vector<std::string> groups_;
    bool active_{true};
    bool active_in_hierarchy_{true};
};

} // namespace voxel
