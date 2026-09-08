#include <algorithm>
#include <stdexcept>
#include <voxel/voxel_grid.hpp>

namespace voxel {

VoxelGrid::VoxelGrid(GridDims dims, Vec3 origin)
    : dims_{dims}, transform_{Basis{}, origin} {
    const bool valid = dims.x > 0 && dims.y > 0 && dims.z > 0 &&
                       dims.x <= max_dim && dims.y <= max_dim &&
                       dims.z <= max_dim;
    if (!valid) {
        throw std::invalid_argument{
            "VoxelGrid dimensions must be within [1, 256] on every axis"};
    }
    voxels_.assign(static_cast<std::size_t>(dims.x) * dims.y * dims.z,
                   MaterialId{0});
    for (std::size_t id = 0; id < palette_size; ++id) {
        palette_[id] = default_material(static_cast<MaterialId>(id));
    }
}

void VoxelGrid::set_origin(Vec3 origin) noexcept {
    if (transform_.origin == origin) {
        return;
    }
    transform_.origin = origin;
    ++transform_version_;
}

void VoxelGrid::set_transform(const Transform& transform) noexcept {
    if (transform_ == transform) {
        return;
    }
    transform_ = transform;
    ++transform_version_;
}

bool VoxelGrid::contains(VoxelCoord coord) const noexcept {
    return coord.x < dims_.x && coord.y < dims_.y && coord.z < dims_.z;
}

std::size_t VoxelGrid::index_of(VoxelCoord coord) const noexcept {
    return coord.x +
           static_cast<std::size_t>(dims_.x) *
               (coord.y + static_cast<std::size_t>(dims_.y) * coord.z);
}

MaterialId VoxelGrid::at(VoxelCoord coord) const {
    if (!contains(coord)) {
        throw std::out_of_range{"VoxelGrid coordinate is outside the grid"};
    }
    return voxels_[index_of(coord)];
}

void VoxelGrid::set(VoxelCoord coord, MaterialId material) {
    if (!contains(coord)) {
        throw std::out_of_range{"VoxelGrid coordinate is outside the grid"};
    }
    voxels_[index_of(coord)] = material;
    ++version_;
}

void VoxelGrid::fill(VoxelBox box, MaterialId material) {
    if (!contains(box.min) || !contains(box.max)) {
        throw std::out_of_range{"VoxelGrid fill box is outside the grid"};
    }
    if (box.max.x < box.min.x || box.max.y < box.min.y ||
        box.max.z < box.min.z) {
        throw std::invalid_argument{"VoxelGrid fill box is inverted"};
    }
    for (std::uint32_t z = box.min.z; z <= box.max.z; ++z) {
        for (std::uint32_t y = box.min.y; y <= box.max.y; ++y) {
            for (std::uint32_t x = box.min.x; x <= box.max.x; ++x) {
                voxels_[index_of(VoxelCoord{x, y, z})] = material;
            }
        }
    }
    ++version_;
}

void VoxelGrid::set_cells(std::span<const MaterialId> cells) {
    if (cells.size() != voxels_.size()) {
        throw std::invalid_argument{
            "VoxelGrid cell count does not match the grid dimensions"};
    }
    std::copy(cells.begin(), cells.end(), voxels_.begin());
    ++version_;
}

void VoxelGrid::set_material(MaterialId id, Material material) noexcept {
    palette_[id] = material;
    ++version_;
}

const Material& VoxelGrid::material(MaterialId id) const noexcept {
    return palette_[id];
}

void VoxelGrid::set_palette(std::span<const Material> palette) {
    if (palette.size() != palette_size) {
        throw std::invalid_argument{
            "VoxelGrid palette must have exactly 256 entries"};
    }
    std::copy(palette.begin(), palette.end(), palette_.begin());
    ++version_;
}

std::span<const MaterialId> VoxelGrid::materials() const noexcept {
    return voxels_;
}

std::span<const Material> VoxelGrid::palette() const noexcept {
    return palette_;
}

} // namespace voxel
