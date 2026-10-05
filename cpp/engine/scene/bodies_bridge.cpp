#include "scene/bodies_bridge.hpp"

#include <optional>
#include <stdexcept>

namespace voxel {

VoxelBodyTable::VoxelBodyTable() : token_{voxel_bodies_create()} {
    if (token_ == 0) {
        throw std::runtime_error{"could not create the voxel body table"};
    }
}

VoxelBodyTable::~VoxelBodyTable() {
    voxel_bodies_destroy(token_);
}

VoxelBodyHandle VoxelBodyTable::insert(const VoxelBodyState& state) const {
    const VoxelBodyRecord record = to_record(state);
    VoxelBodyHandle handle{};
    if (voxel_bodies_insert(token_, &record, &handle) == 0) {
        throw std::runtime_error{"could not add a voxel body"};
    }
    return handle;
}

std::optional<VoxelBodyState>
VoxelBodyTable::find(VoxelBodyHandle handle) const {
    VoxelBodyRecord record{};
    if (voxel_bodies_get(token_, handle, &record) == 0) {
        return std::nullopt;
    }
    return to_state(record);
}

VoxelBodyState VoxelBodyTable::at(VoxelBodyHandle handle) const {
    const std::optional<VoxelBodyState> found = find(handle);
    if (!found.has_value()) {
        throw std::out_of_range{"Handle does not refer to a live object"};
    }
    return *found;
}

bool VoxelBodyTable::contains(VoxelBodyHandle handle) const {
    return find(handle).has_value();
}

void VoxelBodyTable::erase(VoxelBodyHandle handle) const {
    static_cast<void>(voxel_bodies_remove(token_, handle, nullptr));
}

std::span<const VoxelBodyHandle> VoxelBodyTable::handles() const {
    const std::uint64_t revision = voxel_bodies_revision(token_);
    if (revision != handles_revision_) {
        handles_.resize(voxel_bodies_handles(token_, nullptr, 0));
        voxel_bodies_handles(token_, handles_.data(), handles_.size());
        handles_revision_ = revision;
    }
    return handles_;
}

std::uint64_t VoxelBodyTable::physics_step() const {
    return voxel_bodies_physics_step(token_);
}

} // namespace voxel
