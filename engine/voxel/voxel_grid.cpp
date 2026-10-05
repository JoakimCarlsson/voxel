#include "voxel/grid_bridge.hpp"

#include <cstddef>
#include <exception>
#include <utility>
#include <vector>
#include <voxel/voxel_grid.hpp>

namespace voxel {

VoxelGrid::VoxelGrid(GridDims dims, Vec3 origin) : dims_{dims} {
    std::vector<Material> palette(palette_size);
    for (std::size_t id = 0; id < palette_size; ++id) {
        palette[id] = default_material(static_cast<MaterialId>(id));
    }
    GridBridgeState state{};
    VoxelGridInternal::throw_if_failed(voxel_grid_create(
        &dims, &origin, palette.data(), palette.size(), &token_, &state));
    VoxelGridInternal::apply(*this, state);
}

VoxelGrid::VoxelGrid(std::uint64_t token, GridDims dims) noexcept
    : token_{token}, dims_{dims} {}

VoxelGrid::~VoxelGrid() {
    if (token_ != 0) {
        voxel_grid_destroy(token_);
    }
}

VoxelGrid::VoxelGrid(VoxelGrid&& other) noexcept
    : token_{std::exchange(other.token_, 0)}, dims_{other.dims_},
      transform_{other.transform_}, version_{other.version_},
      transform_version_{other.transform_version_},
      cells_{std::move(other.cells_)}, palette_{std::move(other.palette_)},
      mirrored_version_{other.mirrored_version_} {}

VoxelGrid& VoxelGrid::operator=(VoxelGrid&& other) noexcept {
    if (this != &other) {
        if (token_ != 0) {
            voxel_grid_destroy(token_);
        }
        token_ = std::exchange(other.token_, 0);
        dims_ = other.dims_;
        transform_ = other.transform_;
        version_ = other.version_;
        transform_version_ = other.transform_version_;
        cells_ = std::move(other.cells_);
        palette_ = std::move(other.palette_);
        mirrored_version_ = other.mirrored_version_;
    }
    return *this;
}

void VoxelGrid::set_origin(Vec3 origin) noexcept {
    Transform next = transform_;
    next.origin = origin;
    set_transform(next);
}

void VoxelGrid::set_transform(const Transform& transform) noexcept {
    GridBridgeState state{};
    if (voxel_grid_set_transform(token_, &transform, &state) != 0) {
        std::terminate();
    }
    VoxelGridInternal::apply(*this, state);
}

bool VoxelGrid::contains(VoxelCoord coord) const noexcept {
    return coord.x < dims_.x && coord.y < dims_.y && coord.z < dims_.z;
}

MaterialId VoxelGrid::at(VoxelCoord coord) const {
    std::uint32_t material{};
    VoxelGridInternal::throw_if_failed(
        voxel_grid_get(token_, coord, &material));
    return static_cast<MaterialId>(material);
}

void VoxelGrid::set(VoxelCoord coord, MaterialId material) {
    GridBridgeState state{};
    VoxelGridInternal::throw_if_failed(
        voxel_grid_set(token_, coord, material, &state));
    VoxelGridInternal::apply(*this, state);
}

void VoxelGrid::fill(VoxelBox box, MaterialId material) {
    GridBridgeState state{};
    VoxelGridInternal::throw_if_failed(
        voxel_grid_fill(token_, &box, material, &state));
    VoxelGridInternal::apply(*this, state);
}

void VoxelGrid::set_cells(std::span<const MaterialId> cells) {
    GridBridgeState state{};
    VoxelGridInternal::throw_if_failed(
        voxel_grid_set_cells(token_, cells.data(), cells.size(), &state));
    VoxelGridInternal::apply(*this, state);
}

void VoxelGrid::set_material(MaterialId id, Material material) noexcept {
    GridBridgeState state{};
    if (voxel_grid_set_material(token_, id, &material, &state) != 0) {
        std::terminate();
    }
    VoxelGridInternal::apply(*this, state);
}

const Material& VoxelGrid::material(MaterialId id) const noexcept {
    refresh_mirror();
    return palette_[id];
}

void VoxelGrid::set_palette(std::span<const Material> palette) {
    GridBridgeState state{};
    VoxelGridInternal::throw_if_failed(
        voxel_grid_set_palette(token_, palette.data(), palette.size(), &state));
    VoxelGridInternal::apply(*this, state);
}

std::span<const MaterialId> VoxelGrid::materials() const noexcept {
    refresh_mirror();
    return cells_;
}

std::span<const Material> VoxelGrid::palette() const noexcept {
    refresh_mirror();
    return palette_;
}

void VoxelGrid::refresh_mirror() const noexcept {
    if (mirrored_version_ == version_) {
        return;
    }
    cells_.resize(static_cast<std::size_t>(dims_.x) * dims_.y * dims_.z);
    palette_.resize(palette_size);
    voxel_grid_read_cells(token_, cells_.data(), cells_.size());
    voxel_grid_read_palette(token_, palette_.data(), palette_.size());
    mirrored_version_ = version_;
}

} // namespace voxel
