#pragma once

#include <algorithm>
#include <cstdint>
#include <voxel/math.hpp>
#include <voxel/voxel_grid.hpp>

namespace voxel {

struct WorldVolumeDims {
    std::uint32_t x{};
    std::uint32_t y{};
    std::uint32_t z{};
};

class WorldVolume final {
  public:
    static constexpr std::uint32_t alignment = 8;
    static constexpr std::uint32_t max_dim = 1024;

    void set_enabled(bool enabled) noexcept {
        enabled_ = enabled;
    }
    [[nodiscard]] bool enabled() const noexcept {
        return enabled_;
    }

    void set_origin(Vec3 origin) noexcept {
        origin_ = origin;
    }
    [[nodiscard]] Vec3 origin() const noexcept {
        return origin_;
    }

    void set_size(Vec3 size) noexcept;
    [[nodiscard]] Vec3 size() const noexcept;

    [[nodiscard]] WorldVolumeDims dims() const noexcept {
        return dims_;
    }

  private:
    bool enabled_{true};
    Vec3 origin_{-12.8F, -1.6F, -12.8F};
    WorldVolumeDims dims_{256, 64, 256};
};

} // namespace voxel
