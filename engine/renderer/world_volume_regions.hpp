#pragma once

#include "renderer/render_frame.hpp"
#include "renderer/voxel_constants.hpp"

#include <array>
#include <cstdint>
#include <span>
#include <vector>

namespace voxel {

struct CellBox {
    std::array<std::int32_t, 3> min{};
    std::array<std::int32_t, 3> max{};

    [[nodiscard]] bool empty() const noexcept {
        return min[0] >= max[0] || min[1] >= max[1] || min[2] >= max[2];
    }
    [[nodiscard]] std::uint64_t cells() const noexcept;
};

struct WorldVolumeRegion {
    CellBox box{};
    std::uint32_t candidate_offset{};
    std::uint32_t candidate_count{};
};

struct WorldVolumeUpdate {
    bool rebuild{};
    std::vector<WorldVolumeRegion> regions;
    std::vector<std::uint32_t> candidates;
};

class WorldVolumeTracker final {
  public:
    static constexpr std::size_t max_regions = 16;
    static constexpr std::uint64_t max_region_fraction = 8;

    [[nodiscard]] WorldVolumeUpdate update(const RenderWorldVolume& volume,
                                           std::span<const RenderGrid> grids,
                                           std::span<const GridRecord> records);

  private:
    struct Entry {
        VoxelGridHandle handle{};
        std::uint64_t version{};
        std::uint64_t transform_version{};
        CellBox box{};
    };

    [[nodiscard]] bool same_volume(const RenderWorldVolume& volume) const;

    std::vector<Entry> entries_;
    RenderWorldVolume volume_{};
    bool valid_{};
};

[[nodiscard]] CellBox grid_cell_box(const GridRecord& record,
                                    const RenderWorldVolume& volume) noexcept;
[[nodiscard]] bool
grid_fits_world_volume(const GridRecord& record,
                       const RenderWorldVolume& volume) noexcept;
struct WorldBounds {
    Vec3 low{};
    Vec3 high{};
};

[[nodiscard]] WorldBounds grid_world_bounds(const GridRecord& record) noexcept;
[[nodiscard]] std::vector<CellBox> merge_boxes(std::vector<CellBox> boxes);

inline constexpr std::uint32_t fallback_index_header_words = 8;
inline constexpr float fallback_index_cell_meters = 3.2F;
inline constexpr float fallback_index_padding_meters = 0.2F;
inline constexpr std::uint32_t fallback_index_max_cells_per_axis = 128;

[[nodiscard]] std::vector<std::uint32_t>
build_fallback_index(std::span<const GridRecord> records,
                     std::span<const std::uint32_t> fallback);

} // namespace voxel
