#pragma once

#include "platform/dir_watch.hpp"

#include <chrono>
#include <string>
#include <vector>
#include <voxel/project_tree.hpp>

namespace voxel {

inline constexpr std::chrono::milliseconds change_quiet_window{150};

class ChangeCoalescer final {
  public:
    using Clock = std::chrono::steady_clock;

    void push(const RawChange& change, Clock::time_point at);
    [[nodiscard]] std::vector<TreeChange> take_ready(Clock::time_point now);
    [[nodiscard]] bool empty() const noexcept;
    void clear() noexcept;

  private:
    struct Pending {
        std::string relative;
        TreeChangeKind kind{TreeChangeKind::Modified};
        Clock::time_point at{};
    };

    std::vector<Pending> pending_;
    bool overflow_{false};
};

} // namespace voxel
