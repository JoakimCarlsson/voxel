#pragma once

#include "scenarios/staging.hpp"

#include <cstdint>
#include <set>
#include <utility>
#include <vector>

namespace voxel::bench {

inline constexpr std::uint32_t district_side = 96;
inline constexpr float building_pitch = 6.0F;

class District {
  public:
    District();

    void add(Scene& scene, std::uint32_t index);
    void configure_world(Scene& scene) const;

    [[nodiscard]] static Vec3 cell_centre(std::uint32_t cell);
    [[nodiscard]] static float extent_for(std::uint32_t buildings);

  private:
    std::vector<std::uint32_t> order_;
    std::set<std::pair<int, int>> tiles_;
};

} // namespace voxel::bench
