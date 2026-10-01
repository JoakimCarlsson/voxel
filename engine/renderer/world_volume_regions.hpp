#pragma once

#include "renderer/render_frame.hpp"
#include "renderer/voxel_constants.hpp"

#include <array>
#include <cstdint>
#include <span>
#include <vector>

namespace voxel {

/** Half-open integer box of world volume cells, from min inclusive to max
 * exclusive. */
struct CellBox {
    std::array<std::int32_t, 3> min{};
    std::array<std::int32_t, 3> max{};

    /** @brief True when the box has no extent along some axis. */
    [[nodiscard]] bool empty() const noexcept {
        return min[0] >= max[0] || min[1] >= max[1] || min[2] >= max[2];
    }
    /** @brief Number of cells in the box; zero when empty. */
    [[nodiscard]] std::uint64_t cells() const noexcept;
};

/** A dirty cell box with the range of its candidate grids in
 * WorldVolumeUpdate::candidates. */
struct WorldVolumeRegion {
    CellBox box{};
    std::uint32_t candidate_offset{};
    std::uint32_t candidate_count{};
};

/** Result of a tracker update: either a full rebuild or the dirty regions with
 * the grid indices overlapping each. */
struct WorldVolumeUpdate {
    bool rebuild{};
    std::vector<WorldVolumeRegion> regions;
    std::vector<std::uint32_t> candidates;
};

/** Remembers each grid's version and cell box between frames to find which
 * parts of the world volume need rebuilding. */
class WorldVolumeTracker final {
  public:
    static constexpr std::size_t max_regions = 16;
    static constexpr std::uint64_t max_region_fraction = 8;

    /**
     * @brief Compares the grids with the previous call and returns what must be
     * rebuilt. Requests a full rebuild on the first call, when the volume or
     * the grid order changed, or when the dirty regions exceed max_regions or a
     * fraction of the volume; otherwise returns merged dirty regions with their
     * candidate grid indices.
     * @param records One GridRecord per grid, in the same order as grids.
     */
    [[nodiscard]] WorldVolumeUpdate update(const RenderWorldVolume& volume,
                                           std::span<const RenderGrid> grids,
                                           std::span<const GridRecord> records);

  private:
    /** Per-grid state remembered between updates: handle, content and transform
     * versions and cell box. */
    struct Entry {
        VoxelGridHandle handle{};
        std::uint64_t version{};
        std::uint64_t transform_version{};
        CellBox box{};
    };

    /** @brief True when the volume has the same enabled flag, origin and
     * dimensions as the remembered one. */
    [[nodiscard]] bool same_volume(const RenderWorldVolume& volume) const;

    std::vector<Entry> entries_;
    RenderWorldVolume volume_{};
    bool valid_{};
};

/** @brief Cell box a grid covers in the volume, padded by one cell and clamped
 * to the volume. */
[[nodiscard]] CellBox grid_cell_box(const GridRecord& record,
                                    const RenderWorldVolume& volume) noexcept;
/** @brief True when the grid's world bounds lie entirely inside the volume. */
[[nodiscard]] bool
grid_fits_world_volume(const GridRecord& record,
                       const RenderWorldVolume& volume) noexcept;
/** Axis-aligned world-space bounds with low and high corners. */
struct WorldBounds {
    Vec3 low{};
    Vec3 high{};
};

/** @brief Axis-aligned world bounds of the grid's transformed box. */
[[nodiscard]] WorldBounds grid_world_bounds(const GridRecord& record) noexcept;
/** @brief Drops empty boxes and repeatedly unions boxes that overlap or touch
 * until none do. */
[[nodiscard]] std::vector<CellBox> merge_boxes(std::vector<CellBox> boxes);

/** Number of header words at the start of the fallback index. */
inline constexpr std::uint32_t fallback_index_header_words = 8;
/** Minimum edge length in metres of a fallback index cell. */
inline constexpr float fallback_index_cell_meters = 3.2F;
/** Padding in metres added around each grid's bounds in the fallback index. */
inline constexpr float fallback_index_padding_meters = 0.2F;
/** Maximum number of fallback index cells along one axis. */
inline constexpr std::uint32_t fallback_index_max_cells_per_axis = 128;

/**
 * @brief Builds a uniform cell index over the fallback grids as GPU words.
 * The header holds the dimensions, cell size and low corner; then each cell
 * holds an offset and count into a list of grid indices that follows. Returns
 * an empty vector when there are no fallback grids.
 * @param records All grid records.
 * @param fallback Indices into records of the grids to index.
 */
[[nodiscard]] std::vector<std::uint32_t>
build_fallback_index(std::span<const GridRecord> records,
                     std::span<const std::uint32_t> fallback);

} // namespace voxel
