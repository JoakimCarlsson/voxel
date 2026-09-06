#include "core/frame_stats.hpp"

#include <algorithm>

namespace voxel {

void FrameStats::push(const FrameSample& sample) noexcept {
    latest_ = sample;
    history_[next_] = sample.frame_ms;
    next_ = (next_ + 1) % history_capacity;
    size_ = std::min(size_ + 1, history_capacity);
    ++frame_count_;
}

void FrameStats::set_scene_counts(const SceneCounts& counts) noexcept {
    counts_ = counts;
}

float FrameStats::average_frame_ms() const noexcept {
    if (size_ == 0) {
        return 0.0F;
    }
    float total = 0.0F;
    for (std::size_t index = 0; index < size_; ++index) {
        total += history_[index];
    }
    return total / static_cast<float>(size_);
}

float FrameStats::min_frame_ms() const noexcept {
    if (size_ == 0) {
        return 0.0F;
    }
    return *std::min_element(history_.begin(),
                             history_.begin() +
                                 static_cast<std::ptrdiff_t>(size_));
}

float FrameStats::max_frame_ms() const noexcept {
    if (size_ == 0) {
        return 0.0F;
    }
    return *std::max_element(history_.begin(),
                             history_.begin() +
                                 static_cast<std::ptrdiff_t>(size_));
}

float FrameStats::average_fps() const noexcept {
    const float average = average_frame_ms();
    return average > 0.0F ? 1000.0F / average : 0.0F;
}

} // namespace voxel
