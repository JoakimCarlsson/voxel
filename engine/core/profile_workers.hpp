#pragma once

#include <chrono>
#include <cstdint>
#include <memory>
#include <mutex>
#include <utility>
#include <vector>
#include <voxel/profile_capture.hpp>

namespace voxel {

/**
 * @brief Records the profile name the calling thread uses for its stream.
 * @param name Interned profile name id.
 */
void remember_worker_thread_name(std::uint32_t name) noexcept;

/** Per-thread zone streams for threads that are not the frame thread. */
class WorkerStreams final {
  public:
    using Clock = std::chrono::steady_clock;

    /**
     * @brief Creates an empty set of streams.
     * @param start Time origin that zone times are measured from.
     */
    explicit WorkerStreams(Clock::time_point start);

    /**
     * @brief Opens a zone on the calling thread's stream, creating it on first
     * use.
     * @param name Interned profile name id of the zone.
     */
    void begin(std::uint32_t name);
    /**
     * @brief Closes the innermost open zone on the calling thread's stream.
     *
     * Does nothing when the thread has no stream or no open zone.
     */
    void end() noexcept;
    /**
     * @brief Names the calling thread's stream, creating it on first use.
     * @param name Interned profile name id.
     */
    void name_current_thread(std::uint32_t name);
    /**
     * @brief Drains completed zones from every stream.
     * @param frame_begin_ms Frame start, subtracted from zone begin times.
     * @return One root zone per busy stream followed by its zones in begin
     * order.
     */
    [[nodiscard]] std::vector<ProfileZone> collect(double frame_begin_ms);

  private:
    /** A finished zone awaiting collection. */
    struct Completed {
        std::uint32_t name{};
        std::uint32_t depth{};
        double begin_ms{};
        double duration_ms{};
    };

    /** The zones recorded by one thread. */
    struct Stream {
        std::mutex mutex;
        std::uint32_t name{};
        std::vector<Completed> done;
        std::vector<std::pair<std::uint32_t, double>> open;
    };

    /**
     * @brief Finds or creates the calling thread's stream.
     * @return The stream owned by this set for the calling thread.
     */
    [[nodiscard]] Stream& current();
    /**
     * @brief Measures time since the start origin.
     * @return Milliseconds elapsed.
     */
    [[nodiscard]] double elapsed_ms() const noexcept;
    /**
     * @brief Moves one stream's completed zones into a flat zone list.
     * @param zones Output list, appended to.
     * @param stream Stream to drain.
     * @param frame_begin_ms Frame start, subtracted from zone begin times.
     */
    static void append_stream(std::vector<ProfileZone>& zones, Stream& stream,
                              double frame_begin_ms);

    Clock::time_point start_;
    std::uint64_t generation_{};
    std::mutex mutex_;
    std::vector<std::unique_ptr<Stream>> streams_;
};

} // namespace voxel
