#include <stdexcept>
#include <utility>
#include <voxel/entity.hpp>

namespace voxel {

Entity::Entity(EntityConfig config)
    : name_{std::move(config.name)}, transform_{config.transform},
      parent_{config.parent}, active_{config.active},
      active_in_hierarchy_{config.active} {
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

bool Entity::active() const noexcept {
    return active_;
}

bool Entity::active_in_hierarchy() const noexcept {
    return active_in_hierarchy_;
}

std::span<const std::string> Entity::groups() const noexcept {
    return groups_;
}

} // namespace voxel
