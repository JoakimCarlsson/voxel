#include "core/frame_stats.hpp"
#include "tests/check.hpp"

#include <cstddef>

namespace voxel::test {
namespace {

FrameSample sample_with(float frame_ms) noexcept {
    FrameSample sample{};
    sample.frame_ms = frame_ms;
    return sample;
}

} // namespace

void test_frame_stats() {
    FrameStats stats;
    VOXEL_CHECK(stats.history_size() == 0);
    VOXEL_CHECK(stats.frame_count() == 0);
    VOXEL_CHECK(approx(stats.average_frame_ms(), 0.0F));
    VOXEL_CHECK(approx(stats.average_fps(), 0.0F));

    stats.push(sample_with(10.0F));
    stats.push(sample_with(30.0F));
    VOXEL_CHECK(stats.history_size() == 2);
    VOXEL_CHECK(stats.frame_count() == 2);
    VOXEL_CHECK(stats.history_offset() == 0);
    VOXEL_CHECK(approx(stats.latest().frame_ms, 30.0F));
    VOXEL_CHECK(approx(stats.latest().wait_ms, 0.0F));
    VOXEL_CHECK(approx(stats.average_frame_ms(), 20.0F));
    VOXEL_CHECK(approx(stats.min_frame_ms(), 10.0F));
    VOXEL_CHECK(approx(stats.max_frame_ms(), 30.0F));
    VOXEL_CHECK(approx(stats.average_fps(), 50.0F));

    for (std::size_t index = 0; index < FrameStats::history_capacity; ++index) {
        stats.push(sample_with(4.0F));
    }
    VOXEL_CHECK(stats.history_size() == FrameStats::history_capacity);
    VOXEL_CHECK(stats.frame_count() == FrameStats::history_capacity + 2);
    VOXEL_CHECK(stats.history_offset() == 2);
    VOXEL_CHECK(approx(stats.average_frame_ms(), 4.0F));
    VOXEL_CHECK(approx(stats.min_frame_ms(), 4.0F));
    VOXEL_CHECK(approx(stats.max_frame_ms(), 4.0F));

    SceneCounts counts{};
    counts.grids = 3;
    counts.lights = 5;
    counts.voxel_cells = 4096;
    counts.width = 1920;
    counts.height = 1080;
    counts.has_camera = true;
    stats.set_scene_counts(counts);
    VOXEL_CHECK(stats.scene_counts().grids == 3);
    VOXEL_CHECK(stats.scene_counts().voxel_cells == 4096);
    VOXEL_CHECK(stats.scene_counts().width == 1920);
    VOXEL_CHECK(stats.scene_counts().has_camera);
}

} // namespace voxel::test
