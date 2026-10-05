#include "scene/scene_components.hpp"

#include <stdexcept>

namespace voxel {

namespace {

/**
 * @brief Packs an entity handle into a map key.
 * @param entity Handle to pack.
 */
[[nodiscard]] std::uint64_t key_of(EntityHandle entity) noexcept {
    return (static_cast<std::uint64_t>(entity.generation) << 32U) |
           entity.index;
}

} // namespace

ui::Node ComponentSet::ui_node() const {
    return table_->ui_node(entity_);
}

void ComponentSet::set_ui_node(ui::Node node) const {
    table_->set_ui_node(entity_, node);
}

SceneComponents::SceneComponents() : token_{voxel_components_create()} {
    if (token_ == 0) {
        throw std::runtime_error{"could not create the component table"};
    }
}

SceneComponents::~SceneComponents() {
    voxel_components_destroy(token_);
}

void SceneComponents::add(EntityHandle entity) const {
    voxel_components_add_entity(token_, to_c(entity));
}

void SceneComponents::remove(EntityHandle entity) {
    voxel_components_remove_entity(token_, to_c(entity));
    controls_.erase(key_of(entity));
}

ComponentSetPtr SceneComponents::find(EntityHandle entity) const {
    VoxelComponentHandle probe{};
    const bool tracked =
        voxel_components_get(token_, to_c(entity), 0, &probe) != 0;
    return ComponentSetPtr{ComponentSet{*this, entity}, tracked};
}

ComponentSet SceneComponents::at(EntityHandle entity) const {
    VoxelComponentHandle probe{};
    if (voxel_components_get(token_, to_c(entity), 0, &probe) == 0) {
        throw std::out_of_range{"Handle does not refer to a live entity"};
    }
    return ComponentSet{*this, entity};
}

void SceneComponents::record(SceneChangeKind kind, EntityHandle entity,
                             EntityHandle related,
                             SceneComponentRef component) const {
    voxel_components_record(
        token_, static_cast<std::uint8_t>(kind), to_c(entity), to_c(related),
        static_cast<std::uint8_t>(component.kind),
        VoxelComponentHandle{component.index, component.generation});
}

std::span<const SceneChange> SceneComponents::changes() const {
    const std::uint64_t revision = voxel_components_revision(token_);
    if (revision != changes_revision_) {
        changes_.resize(voxel_components_changes(token_, nullptr, 0));
        voxel_components_changes(token_, changes_.data(), changes_.size());
        changes_revision_ = revision;
    }
    return changes_;
}

void SceneComponents::clear_changes() const {
    voxel_components_clear_changes(token_);
}

std::uint64_t SceneComponents::sequence() const {
    return voxel_components_sequence(token_);
}

std::uint64_t SceneComponents::next_name() const {
    return voxel_components_next_name(token_);
}

void SceneComponents::record_pose(RigidBodyHandle body,
                                  const Pose& pose) const {
    voxel_components_record_pose(token_, to_c(body), pose.position,
                                 pose.rotation);
}

void SceneComponents::clear_pose(RigidBodyHandle body) const {
    voxel_components_clear_pose(token_, to_c(body));
}

std::optional<Transform>
SceneComponents::interpolated_pose(RigidBodyHandle body, float fraction) const {
    Transform transform{};
    if (voxel_components_interpolated_pose(token_, to_c(body), fraction,
                                           &transform) == 0) {
        return std::nullopt;
    }
    return transform;
}

ui::Node SceneComponents::ui_node(EntityHandle entity) const {
    const auto found = controls_.find(key_of(entity));
    return found == controls_.end() ? ui::Node{} : found->second;
}

void SceneComponents::set_ui_node(EntityHandle entity, ui::Node node) const {
    if (node) {
        controls_.insert_or_assign(key_of(entity), node);
    } else {
        controls_.erase(key_of(entity));
    }
}

} // namespace voxel
