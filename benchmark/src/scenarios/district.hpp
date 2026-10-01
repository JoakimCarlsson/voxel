#pragma once

#include "scenarios/staging.hpp"

#include <cstdint>
#include <set>
#include <utility>
#include <vector>

namespace voxel::bench {

inline constexpr std::uint32_t district_side = 96;
inline constexpr float building_pitch = 6.0F;

/**
 * A square grid of buildings that is filled from the centre outward.
 */
class District {
  public:
    /** Prepares the order in which cells are filled. */
    District();

    /**
     * Adds the building for an index, and the ground tile under it when it is
     * new.
     */
    void add(Scene& scene, std::uint32_t index);
    /** Enables and places the world volume over the district. */
    void configure_world(Scene& scene) const;

    /** Returns the centre of a grid cell. */
    [[nodiscard]] static Vec3 cell_centre(std::uint32_t cell);
    /** Returns the side of the square that a number of buildings fills. */
    [[nodiscard]] static float extent_for(std::uint32_t buildings);

  private:
    std::vector<std::uint32_t> order_;
    std::set<std::pair<int, int>> tiles_;
};

} // namespace voxel::bench
