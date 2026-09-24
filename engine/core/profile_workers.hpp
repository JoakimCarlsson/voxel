#pragma once

#include <chrono>
#include <cstdint>
#include <memory>
#include <mutex>
#include <utility>
#include <vector>
#include <voxel/profile_capture.hpp>

namespace voxel {

void remember_worker_thread_name(std::uint32_t name) noexcept;

class WorkerStreams final {
  public:
    using Clock = std::chrono::steady_clock;

    explicit WorkerStreams(Clock::time_point start);

    void begin(std::uint32_t name);
    void end() noexcept;
    void name_current_thread(std::uint32_t name);
    [[nodiscard]] std::vector<ProfileZone> collect(double frame_begin_ms);

  private:
    struct Completed {
        std::uint32_t name{};
        std::uint32_t depth{};
        double begin_ms{};
        double duration_ms{};
    };

    struct Stream {
        std::mutex mutex;
        std::uint32_t name{};
        std::vector<Completed> done;
        std::vector<std::pair<std::uint32_t, double>> open;
    };

    [[nodiscard]] Stream& current();
    [[nodiscard]] double elapsed_ms() const noexcept;
    static void append_stream(std::vector<ProfileZone>& zones, Stream& stream,
                              double frame_begin_ms);

    Clock::time_point start_;
    std::uint64_t generation_{};
    std::mutex mutex_;
    std::vector<std::unique_ptr<Stream>> streams_;
};

} // namespace voxel
