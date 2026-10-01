#pragma once

#include "platform/dir_watch.hpp"

#include <chrono>
#include <string>
#include <vector>
#include <voxel/project_tree.hpp>

namespace voxel {

/**
 * Time a path must stay unchanged before its change is reported.
 */
inline constexpr std::chrono::milliseconds change_quiet_window{150};

/**
 * @brief Merges bursts of raw directory events into one change per path after a
 * quiet window.
 */
class ChangeCoalescer final {
  public:
    using Clock = std::chrono::steady_clock;

    /**
     * @brief Records a raw change, merging it with any pending change for the
     * same path.
     * @param change The raw event; an overflow discards pending changes and
     * forces a rescan.
     * @param at Time the event was observed.
     */
    void push(const RawChange& change, Clock::time_point at);
    /**
     * @brief Removes and returns the changes that have been quiet for the whole
     * window.
     * @param now Current time.
     * @return Ready changes, or a single Rescanned change after an overflow.
     */
    [[nodiscard]] std::vector<TreeChange> take_ready(Clock::time_point now);
    /**
     * @brief Reports whether nothing is pending.
     * @return True when no change and no overflow is pending.
     */
    [[nodiscard]] bool empty() const noexcept;
    /**
     * @brief Discards all pending changes and any overflow.
     */
    void clear() noexcept;

  private:
    /**
     * A pending change for one relative path and the time of its latest event.
     */
    struct Pending {
        std::string relative;
        TreeChangeKind kind{TreeChangeKind::Modified};
        Clock::time_point at{};
    };

    std::vector<Pending> pending_;
    bool overflow_{false};
};

} // namespace voxel
