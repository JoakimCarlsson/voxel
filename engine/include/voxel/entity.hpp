#pragma once

#include <span>
#include <string>
#include <string_view>
#include <vector>
#include <voxel/handle.hpp>
#include <voxel/math.hpp>

namespace voxel {

struct EntityConfig {
    std::string name;
    Transform transform{};
    EntityHandle parent{};
};

class Entity final {
  public:
    explicit Entity(EntityConfig config);

    [[nodiscard]] std::string_view name() const noexcept;
    [[nodiscard]] const Transform& transform() const noexcept;
    [[nodiscard]] EntityHandle parent() const noexcept;
    [[nodiscard]] std::span<const EntityHandle> children() const noexcept;

  private:
    friend class Scene;

    std::string name_;
    Transform transform_{};
    EntityHandle parent_{};
    std::vector<EntityHandle> children_;
};

} // namespace voxel
