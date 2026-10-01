#include "renderer/world_volume_regions.hpp"

#include <algorithm>
#include <array>
#include <bit>
#include <cmath>

namespace voxel {

namespace {

constexpr std::int32_t box_margin = 1;

/** @brief True when the boxes overlap or touch on every axis. */
[[nodiscard]] bool overlaps(const CellBox& a, const CellBox& b) noexcept {
    for (std::size_t axis = 0; axis < 3; ++axis) {
        if (a.max[axis] < b.min[axis] || b.max[axis] < a.min[axis]) {
            return false;
        }
    }
    return true;
}

/** @brief Smallest box containing both boxes. */
[[nodiscard]] CellBox united(const CellBox& a, const CellBox& b) noexcept {
    CellBox box{};
    for (std::size_t axis = 0; axis < 3; ++axis) {
        box.min[axis] = std::min(a.min[axis], b.min[axis]);
        box.max[axis] = std::max(a.max[axis], b.max[axis]);
    }
    return box;
}

/** @brief Total cell count of the volume. */
[[nodiscard]] std::uint64_t volume_cells(const RenderWorldVolume& volume) {
    return std::uint64_t{volume.dims.x} * volume.dims.y * volume.dims.z;
}

/** @brief An update that requests rebuilding the whole volume. */
[[nodiscard]] WorldVolumeUpdate full_rebuild() {
    WorldVolumeUpdate update{};
    update.rebuild = true;
    return update;
}

/** World-space low and high corners of a grid's bounds. */
struct GridBounds {
    Vec3 low{};
    Vec3 high{};
};

/** @brief Axis-aligned world bounds of the grid's transformed box, from its
 * origin and scaled basis edges. */
[[nodiscard]] GridBounds grid_bounds(const GridRecord& record) noexcept {
    const float voxel = VoxelGrid::voxel_size_meters;
    const std::array<Vec3, 3> edges{
        record.basis_x * (static_cast<float>(record.dims[0]) * voxel),
        record.basis_y * (static_cast<float>(record.dims[1]) * voxel),
        record.basis_z * (static_cast<float>(record.dims[2]) * voxel)};
    GridBounds bounds{record.origin, record.origin};
    for (const Vec3& edge : edges) {
        bounds.low = Vec3{bounds.low.x + std::min(edge.x, 0.0F),
                          bounds.low.y + std::min(edge.y, 0.0F),
                          bounds.low.z + std::min(edge.z, 0.0F)};
        bounds.high = Vec3{bounds.high.x + std::max(edge.x, 0.0F),
                           bounds.high.y + std::max(edge.y, 0.0F),
                           bounds.high.z + std::max(edge.z, 0.0F)};
    }
    return bounds;
}

/** Extent of one grid on one axis within the fallback index: lower and upper
 * bounds, index origin and cell count. */
struct AxisSpan {
    float lower{};
    float upper{};
    float origin{};
    std::uint32_t count{};
};

} // namespace

std::uint64_t CellBox::cells() const noexcept {
    if (empty()) {
        return 0;
    }
    std::uint64_t count = 1;
    for (std::size_t axis = 0; axis < 3; ++axis) {
        count *= static_cast<std::uint64_t>(max[axis] - min[axis]);
    }
    return count;
}

CellBox grid_cell_box(const GridRecord& record,
                      const RenderWorldVolume& volume) noexcept {
    const float voxel = VoxelGrid::voxel_size_meters;
    const GridBounds bounds = grid_bounds(record);
    const std::array<float, 3> lows{(bounds.low.x - volume.origin.x) / voxel,
                                    (bounds.low.y - volume.origin.y) / voxel,
                                    (bounds.low.z - volume.origin.z) / voxel};
    const std::array<float, 3> highs{(bounds.high.x - volume.origin.x) / voxel,
                                     (bounds.high.y - volume.origin.y) / voxel,
                                     (bounds.high.z - volume.origin.z) / voxel};
    const std::array<std::uint32_t, 3> dims{volume.dims.x, volume.dims.y,
                                            volume.dims.z};
    CellBox box{};
    for (std::size_t axis = 0; axis < 3; ++axis) {
        const auto limit = static_cast<float>(dims[axis]);
        const float first =
            std::clamp(std::floor(lows[axis]) - box_margin, 0.0F, limit);
        const float last =
            std::clamp(std::ceil(highs[axis]) + box_margin, 0.0F, limit);
        box.min[axis] = static_cast<std::int32_t>(first);
        box.max[axis] = static_cast<std::int32_t>(last);
    }
    return box;
}

WorldBounds grid_world_bounds(const GridRecord& record) noexcept {
    const GridBounds bounds = grid_bounds(record);
    return WorldBounds{bounds.low, bounds.high};
}

bool grid_fits_world_volume(const GridRecord& record,
                            const RenderWorldVolume& volume) noexcept {
    const GridBounds bounds = grid_bounds(record);
    const Vec3 end = volume.origin + Vec3{static_cast<float>(volume.dims.x),
                                          static_cast<float>(volume.dims.y),
                                          static_cast<float>(volume.dims.z)} *
                                         VoxelGrid::voxel_size_meters;
    return bounds.low.x >= volume.origin.x && bounds.low.y >= volume.origin.y &&
           bounds.low.z >= volume.origin.z && bounds.high.x <= end.x &&
           bounds.high.y <= end.y && bounds.high.z <= end.z;
}

std::vector<std::uint32_t>
build_fallback_index(std::span<const GridRecord> records,
                     std::span<const std::uint32_t> fallback) {
    if (fallback.empty()) {
        return {};
    }
    std::vector<GridBounds> bounds;
    bounds.reserve(fallback.size());
    for (const std::uint32_t index : fallback) {
        GridBounds box = grid_bounds(records[index]);
        const Vec3 pad{fallback_index_padding_meters,
                       fallback_index_padding_meters,
                       fallback_index_padding_meters};
        bounds.push_back(GridBounds{box.low - pad, box.high + pad});
    }
    Vec3 low = bounds.front().low;
    Vec3 high = bounds.front().high;
    for (const GridBounds& box : bounds) {
        low = Vec3{std::min(low.x, box.low.x), std::min(low.y, box.low.y),
                   std::min(low.z, box.low.z)};
        high = Vec3{std::max(high.x, box.high.x), std::max(high.y, box.high.y),
                    std::max(high.z, box.high.z)};
    }
    const float longest =
        std::max({high.x - low.x, high.y - low.y, high.z - low.z});
    const float cell = std::max(
        fallback_index_cell_meters,
        longest / static_cast<float>(fallback_index_max_cells_per_axis));
    const auto cells_along = [cell](float extent) {
        return std::clamp(static_cast<std::uint32_t>(std::ceil(extent / cell)),
                          1U, fallback_index_max_cells_per_axis);
    };
    const std::array<std::uint32_t, 3> dims{cells_along(high.x - low.x),
                                            cells_along(high.y - low.y),
                                            cells_along(high.z - low.z)};
    const auto cell_range = [cell](const AxisSpan& span) {
        const auto first = static_cast<std::int64_t>(
            std::floor((span.lower - span.origin) / cell));
        const auto last = static_cast<std::int64_t>(
            std::floor((span.upper - span.origin) / cell));
        return std::array<std::uint32_t, 2>{
            static_cast<std::uint32_t>(
                std::clamp<std::int64_t>(first, 0, span.count - 1)),
            static_cast<std::uint32_t>(
                std::clamp<std::int64_t>(last, 0, span.count - 1))};
    };
    const std::size_t cell_count =
        static_cast<std::size_t>(dims[0]) * dims[1] * dims[2];
    std::vector<std::vector<std::uint32_t>> lists(cell_count);
    for (std::size_t i = 0; i < fallback.size(); ++i) {
        const auto x = cell_range(
            AxisSpan{bounds[i].low.x, bounds[i].high.x, low.x, dims[0]});
        const auto y = cell_range(
            AxisSpan{bounds[i].low.y, bounds[i].high.y, low.y, dims[1]});
        const auto z = cell_range(
            AxisSpan{bounds[i].low.z, bounds[i].high.z, low.z, dims[2]});
        for (std::uint32_t cz = z[0]; cz <= z[1]; ++cz) {
            for (std::uint32_t cy = y[0]; cy <= y[1]; ++cy) {
                for (std::uint32_t cx = x[0]; cx <= x[1]; ++cx) {
                    lists[(static_cast<std::size_t>(cz) * dims[1] + cy) *
                              dims[0] +
                          cx]
                        .push_back(fallback[i]);
                }
            }
        }
    }
    std::vector<std::uint32_t> words(fallback_index_header_words +
                                     cell_count * 2);
    words[0] = dims[0];
    words[1] = dims[1];
    words[2] = dims[2];
    words[3] = std::bit_cast<std::uint32_t>(cell);
    words[4] = std::bit_cast<std::uint32_t>(low.x);
    words[5] = std::bit_cast<std::uint32_t>(low.y);
    words[6] = std::bit_cast<std::uint32_t>(low.z);
    for (std::size_t c = 0; c < cell_count; ++c) {
        words[fallback_index_header_words + c * 2] =
            static_cast<std::uint32_t>(words.size());
        words[fallback_index_header_words + c * 2 + 1] =
            static_cast<std::uint32_t>(lists[c].size());
        words.insert(words.end(), lists[c].begin(), lists[c].end());
    }
    return words;
}

std::vector<CellBox> merge_boxes(std::vector<CellBox> boxes) {
    std::erase_if(boxes, [](const CellBox& box) { return box.empty(); });
    bool merged = true;
    while (merged) {
        merged = false;
        for (std::size_t i = 0; i < boxes.size() && !merged; ++i) {
            for (std::size_t j = i + 1; j < boxes.size(); ++j) {
                if (overlaps(boxes[i], boxes[j])) {
                    boxes[i] = united(boxes[i], boxes[j]);
                    boxes.erase(boxes.begin() + static_cast<std::ptrdiff_t>(j));
                    merged = true;
                    break;
                }
            }
        }
    }
    return boxes;
}

bool WorldVolumeTracker::same_volume(const RenderWorldVolume& volume) const {
    return volume.enabled == volume_.enabled &&
           volume.origin == volume_.origin && volume.dims.x == volume_.dims.x &&
           volume.dims.y == volume_.dims.y && volume.dims.z == volume_.dims.z;
}

WorldVolumeUpdate
WorldVolumeTracker::update(const RenderWorldVolume& volume,
                           std::span<const RenderGrid> grids,
                           std::span<const GridRecord> records) {
    std::vector<Entry> entries;
    entries.reserve(grids.size());
    for (std::size_t index = 0; index < grids.size(); ++index) {
        entries.push_back(Entry{grids[index].handle,
                                grids[index].grid->version(),
                                grids[index].grid->transform_version(),
                                grid_cell_box(records[index], volume)});
    }

    const bool same_order = valid_ && same_volume(volume) &&
                            entries.size() == entries_.size() &&
                            std::ranges::equal(entries, entries_, {},
                                               &Entry::handle, &Entry::handle);
    std::vector<CellBox> dirty;
    if (same_order) {
        for (std::size_t index = 0; index < entries.size(); ++index) {
            const Entry& now = entries[index];
            const Entry& before = entries_[index];
            if (now.version != before.version ||
                now.transform_version != before.transform_version) {
                dirty.push_back(before.box);
                dirty.push_back(now.box);
            }
        }
    }
    entries_ = std::move(entries);
    volume_ = volume;
    const bool was_valid = valid_;
    valid_ = true;
    if (!was_valid || !same_order) {
        return full_rebuild();
    }

    const std::vector<CellBox> boxes = merge_boxes(std::move(dirty));
    std::uint64_t dirty_cells = 0;
    for (const CellBox& box : boxes) {
        dirty_cells += box.cells();
    }
    if (boxes.size() > max_regions ||
        dirty_cells * max_region_fraction > volume_cells(volume)) {
        return full_rebuild();
    }

    WorldVolumeUpdate update{};
    for (const CellBox& box : boxes) {
        WorldVolumeRegion region{};
        region.box = box;
        region.candidate_offset =
            static_cast<std::uint32_t>(update.candidates.size());
        for (std::size_t index = 0; index < entries_.size(); ++index) {
            if (overlaps(entries_[index].box, box)) {
                update.candidates.push_back(static_cast<std::uint32_t>(index));
            }
        }
        region.candidate_count =
            static_cast<std::uint32_t>(update.candidates.size()) -
            region.candidate_offset;
        update.regions.push_back(region);
    }
    return update;
}

} // namespace voxel
