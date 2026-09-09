#pragma once

#include <array>
#include <cstddef>
#include <cstdint>

namespace voxel {

struct FrameSample {
    float frame_ms{};
    float events_ms{};
    float physics_ms{};
    float update_ms{};
    float build_ms{};
    float ui_ms{};
    float wait_ms{};
    float record_ms{};
    float submit_ms{};
};

struct SceneCounts {
    std::size_t entities{};
    std::size_t inactive_entities{};
    std::size_t groups{};
    std::size_t queued_entities{};
    std::size_t recent_changes{};
    std::size_t grids{};
    std::size_t lights{};
    std::uint64_t voxel_cells{};
    std::uint32_t width{};
    std::uint32_t height{};
    bool has_camera{};
    std::uint32_t physics_steps{};
    std::uint32_t awake_bodies{};
    std::uint32_t sleeping_bodies{};
    std::uint32_t inactive_bodies{};
    std::uint32_t contacts{};
    std::size_t dirty_transforms{};
    std::uint64_t invalidated_transforms{};
    std::uint64_t resolved_transforms{};
    std::uint64_t synchronized_transforms{};
    std::size_t interpolated_bodies{};
    bool interpolation{};
};

class FrameStats final {
  public:
    static constexpr std::size_t history_capacity = 240;

    void push(const FrameSample& sample) noexcept;
    void set_scene_counts(const SceneCounts& counts) noexcept;

    [[nodiscard]] const FrameSample& latest() const noexcept {
        return latest_;
    }
    [[nodiscard]] const SceneCounts& scene_counts() const noexcept {
        return counts_;
    }
    [[nodiscard]] const std::array<float, history_capacity>&
    frame_ms_history() const noexcept {
        return history_;
    }
    [[nodiscard]] std::size_t history_size() const noexcept {
        return size_;
    }
    [[nodiscard]] std::size_t history_offset() const noexcept {
        return size_ < history_capacity ? 0 : next_;
    }
    [[nodiscard]] std::uint64_t frame_count() const noexcept {
        return frame_count_;
    }

    [[nodiscard]] float average_frame_ms() const noexcept;
    [[nodiscard]] float min_frame_ms() const noexcept;
    [[nodiscard]] float max_frame_ms() const noexcept;
    [[nodiscard]] float average_fps() const noexcept;

  private:
    std::array<float, history_capacity> history_{};
    std::size_t next_{};
    std::size_t size_{};
    std::uint64_t frame_count_{};
    FrameSample latest_{};
    SceneCounts counts_{};
};

} // namespace voxel
