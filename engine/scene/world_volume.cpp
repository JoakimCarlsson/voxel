#include <voxel/world_volume.hpp>

namespace voxel {

namespace {

/**
 * @brief Converts a world extent to a voxel count rounded up to the volume
 * alignment and capped at the maximum.
 * @param extent Size along one axis in meters.
 * @return Aligned voxel count along that axis.
 */
[[nodiscard]] std::uint32_t axis_dims(float extent) noexcept {
    const float voxels = extent / VoxelGrid::voxel_size_meters;
    const auto rounded = static_cast<std::uint32_t>(
        std::max(voxels, static_cast<float>(WorldVolume::alignment)));
    const std::uint32_t aligned =
        ((rounded + WorldVolume::alignment - 1) / WorldVolume::alignment) *
        WorldVolume::alignment;
    return std::min(aligned, WorldVolume::max_dim);
}

} // namespace

void WorldVolume::set_size(Vec3 size) noexcept {
    dims_ = WorldVolumeDims{axis_dims(size.x), axis_dims(size.y),
                            axis_dims(size.z)};
}

Vec3 WorldVolume::size() const noexcept {
    return Vec3{static_cast<float>(dims_.x) * VoxelGrid::voxel_size_meters,
                static_cast<float>(dims_.y) * VoxelGrid::voxel_size_meters,
                static_cast<float>(dims_.z) * VoxelGrid::voxel_size_meters};
}

} // namespace voxel
