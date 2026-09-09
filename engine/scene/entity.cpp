#include <stdexcept>
#include <utility>
#include <voxel/entity.hpp>

namespace voxel {

Entity::Entity(EntityConfig config)
    : name_{std::move(config.name)}, transform_{config.transform},
      parent_{config.parent} {
    if (name_.empty()) {
        throw std::invalid_argument{"Entity name must not be empty"};
    }
}

std::string_view Entity::name() const noexcept {
    return name_;
}

const Transform& Entity::transform() const noexcept {
    return transform_;
}

EntityHandle Entity::parent() const noexcept {
    return parent_;
}

std::span<const EntityHandle> Entity::children() const noexcept {
    return children_;
}

} // namespace voxel
