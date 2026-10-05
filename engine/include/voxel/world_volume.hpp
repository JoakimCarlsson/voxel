#pragma once

#include <algorithm>
#include <cstdint>
#include <voxel/math.hpp>
#include <voxel/scene_native.hpp>
#include <voxel/voxel_grid.hpp>

namespace voxel {

/** @brief World volume extent in voxels per axis. */
struct WorldVolumeDims {
    std::uint32_t x{};
    std::uint32_t y{};
    std::uint32_t z{};
};

/** @brief The aligned voxel region that the world occupies. */
class WorldVolume final {
  public:
    static constexpr std::uint32_t alignment = 8;
    static constexpr std::uint32_t max_dim = 1024;

    /** @brief Enables or disables the volume. */
    void set_enabled(bool enabled) noexcept {
        enabled_ = enabled;
    }
    /** @brief Reports whether the volume is enabled. */
    [[nodiscard]] bool enabled() const noexcept {
        return enabled_;
    }

    /** @brief Sets the world position of the volume corner. */
    void set_origin(Vec3 origin) noexcept {
        origin_ = origin;
    }
    /** @brief Returns the world position of the volume corner. */
    [[nodiscard]] Vec3 origin() const noexcept {
        return origin_;
    }

    /**
     * @brief Sets the extent in meters, converted to aligned voxel dimensions.
     */
    void set_size(Vec3 size) noexcept {
        std::uint32_t dims[3]{};
        voxel_volume_dims(size, dims);
        dims_ = WorldVolumeDims{dims[0], dims[1], dims[2]};
    }
    /** @brief Returns the extent in meters. */
    [[nodiscard]] Vec3 size() const noexcept {
        const std::uint32_t dims[3]{dims_.x, dims_.y, dims_.z};
        Vec3 result{};
        voxel_volume_size(dims, &result);
        return result;
    }

    /** @brief Returns the extent in voxels. */
    [[nodiscard]] WorldVolumeDims dims() const noexcept {
        return dims_;
    }

  private:
    bool enabled_{true};
    Vec3 origin_{-12.8F, -1.6F, -12.8F};
    WorldVolumeDims dims_{256, 64, 256};
};

} // namespace voxel
