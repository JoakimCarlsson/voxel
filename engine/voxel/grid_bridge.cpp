#include "voxel/grid_bridge.hpp"

#include <algorithm>
#include <stdexcept>
#include <utility>

namespace voxel {

void VoxelGridInternal::throw_if_failed(std::int32_t status) {
    switch (status) {
    case 0:
        return;
    case 0x0101:
        throw std::out_of_range{"VoxelGrid coordinate is outside the grid"};
    case 0x0102:
        throw std::out_of_range{"VoxelGrid fill box is outside the grid"};
    case 0x0201:
        throw std::invalid_argument{
            "VoxelGrid dimensions must be within [1, 256] on every axis"};
    case 0x0202:
        throw std::invalid_argument{"VoxelGrid fill box is inverted"};
    case 0x0203:
        throw std::invalid_argument{
            "VoxelGrid cell count does not match the grid dimensions"};
    case 0x0204:
        throw std::invalid_argument{
            "VoxelGrid palette must have exactly 256 entries"};
    default:
        throw std::runtime_error{"The voxel grid failed"};
    }
}

void VoxelGridInternal::apply(VoxelGrid& grid,
                              const GridBridgeState& state) noexcept {
    grid.transform_ = state.transform;
    grid.version_ = state.version;
    grid.transform_version_ = state.transform_version;
}

VoxelGrid VoxelGridInternal::adopt(std::uint64_t token, GridDims dims,
                                   const GridBridgeState& state) {
    VoxelGrid grid{token, dims};
    apply(grid, state);
    return grid;
}

GridDamage::GridDamage(const VoxelGrid& grid)
    : token_{voxel_damage_create(VoxelGridInternal::token(grid))} {
    if (token_ == 0) {
        throw std::runtime_error{"Could not create the voxel damage field"};
    }
}

GridDamage::~GridDamage() {
    if (token_ != 0) {
        voxel_damage_destroy(token_);
    }
}

GridDamage::GridDamage(GridDamage&& other) noexcept
    : token_{std::exchange(other.token_, 0)} {}

GridDamage& GridDamage::operator=(GridDamage&& other) noexcept {
    if (this != &other) {
        if (token_ != 0) {
            voxel_damage_destroy(token_);
        }
        token_ = std::exchange(other.token_, 0);
    }
    return *this;
}

void GridDamage::add_impact(const VoxelGrid& grid, const Transform& body,
                            const Vec3& point, float impulse,
                            const GridImpactParams& params) const {
    VoxelGridInternal::throw_if_failed(
        voxel_damage_add_impact(token_, VoxelGridInternal::token(grid), &body,
                                &point, impulse, &params));
}

GridFracture::GridFracture(std::uint64_t token,
                           const GridFractureSummary& summary) noexcept
    : token_{token}, summary_{summary} {}

std::optional<GridFracture> GridFracture::analyze(const VoxelGrid& grid,
                                                  const GridDamage& damage,
                                                  std::int32_t anchor_below,
                                                  bool dynamic_source) {
    std::uint64_t token{};
    GridFractureSummary summary{};
    VoxelGridInternal::throw_if_failed(voxel_grid_fracture(
        VoxelGridInternal::token(grid), damage.token(), anchor_below,
        dynamic_source ? 1U : 0U, &token, &summary));
    if (token == 0) {
        return std::nullopt;
    }
    return GridFracture{token, summary};
}

GridFracture::~GridFracture() {
    if (token_ != 0) {
        voxel_fracture_destroy(token_);
    }
}

GridFracture::GridFracture(GridFracture&& other) noexcept
    : token_{std::exchange(other.token_, 0)}, summary_{other.summary_} {}

GridFracture& GridFracture::operator=(GridFracture&& other) noexcept {
    if (this != &other) {
        if (token_ != 0) {
            voxel_fracture_destroy(token_);
        }
        token_ = std::exchange(other.token_, 0);
        summary_ = other.summary_;
    }
    return *this;
}

std::vector<GridFailedCell> GridFracture::failed_cells() const {
    std::vector<GridFailedCell> cells(summary_.failed_voxels);
    voxel_fracture_failed_cells(token_, cells.data(), cells.size());
    return cells;
}

GridComponent GridFracture::component(FractureGroup group,
                                      std::uint32_t index) const {
    GridComponent component{};
    VoxelGridInternal::throw_if_failed(voxel_fracture_component(
        token_, static_cast<std::uint32_t>(group), index, &component));
    return component;
}

VoxelGrid GridFracture::take_piece(FractureGroup group, std::uint32_t index,
                                   const Transform& transform) const {
    const GridComponent bounds = component(group, index);
    std::uint64_t token{};
    GridBridgeState state{};
    VoxelGridInternal::throw_if_failed(
        voxel_fracture_take_piece(token_, static_cast<std::uint32_t>(group),
                                  index, &transform, &token, &state));
    const GridDims dims{bounds.max.x - bounds.min.x + 1,
                        bounds.max.y - bounds.min.y + 1,
                        bounds.max.z - bounds.min.z + 1};
    return VoxelGridInternal::adopt(token, dims, state);
}

void GridFracture::retain_in(VoxelGrid& source) const {
    GridBridgeState state{};
    VoxelGridInternal::throw_if_failed(voxel_fracture_retain(
        token_, VoxelGridInternal::token(source), &state));
    VoxelGridInternal::apply(source, state);
}

} // namespace voxel
