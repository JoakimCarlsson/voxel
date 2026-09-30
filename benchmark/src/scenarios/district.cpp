#include "scenarios/district.hpp"

#include <algorithm>
#include <cmath>

namespace voxel::bench {

namespace {

constexpr std::uint32_t footprint = 40;
constexpr float tile_size = 25.0F;

} // namespace

District::District() : order_{centre_out_order(district_side)} {}

Vec3 District::cell_centre(std::uint32_t cell) {
    const std::uint32_t row = cell / district_side;
    const float middle = 0.5F * static_cast<float>(district_side - 1);
    return {(static_cast<float>(cell % district_side) - middle) *
                building_pitch,
            0.0F, (static_cast<float>(row) - middle) * building_pitch};
}

float District::extent_for(std::uint32_t buildings) {
    const float cells = std::sqrt(static_cast<float>(std::max(buildings, 1U)));
    return std::min(cells, static_cast<float>(district_side)) * building_pitch;
}

void District::configure_world(Scene& scene) const {
    constexpr float span = 102.4F;
    scene.world_volume().set_enabled(true);
    scene.world_volume().set_origin({-0.5F * span, -0.4F, -0.5F * span});
    scene.world_volume().set_size({span, 12.8F, span});
}

void District::add(Scene& scene, std::uint32_t index) {
    const std::uint32_t cell = order_[index % order_.size()];
    const Vec3 centre = cell_centre(cell);
    const int tile_x = static_cast<int>(std::floor(centre.x / tile_size));
    const int tile_z = static_cast<int>(std::floor(centre.z / tile_size));
    if (tiles_.insert({tile_x, tile_z}).second) {
        add_ground_tile(scene, {static_cast<float>(tile_x) * tile_size, 0.0F,
                                static_cast<float>(tile_z) * tile_size});
    }
    const std::uint32_t height = 30 + 10 * (cell * 2654435761U >> 29) % 6;
    const float half = 0.05F * static_cast<float>(footprint);
    add_building(scene, {centre.x - half, 0.0F, centre.z - half}, footprint,
                 height, footprint);
}

} // namespace voxel::bench
