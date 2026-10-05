#pragma once

#include <cstdint>
#include <filesystem>
#include <span>
#include <string_view>
#include <vector>
#include <voxel/profile_capture.hpp>

namespace voxel {

/**
 * Owns a capture file written by the Rust diagnostic crate and records CPU and
 * GPU zones and counters per frame into it.
 */
class FrameProfiler final {
  public:
    /**
     * @brief Creates the capture file and writes its header.
     * @param output Capture path; parent directories are created.
     * @throws std::runtime_error When the file cannot be opened.
     */
    explicit FrameProfiler(const std::filesystem::path& output);
    /** @brief Finishes the capture. */
    ~FrameProfiler();

    FrameProfiler(const FrameProfiler&) = delete;
    FrameProfiler& operator=(const FrameProfiler&) = delete;
    FrameProfiler(FrameProfiler&&) = delete;
    FrameProfiler& operator=(FrameProfiler&&) = delete;

    /** @brief Opens the startup frame, written as its own record kind. */
    void begin_startup() const;
    /**
     * @brief Opens a frame.
     * @param index Frame number.
     * @param warmup Whether the frame is flagged as warmup.
     */
    void begin_frame(std::uint64_t index, bool warmup) const;
    /** @brief Closes the open frame and writes it, or holds it for GPU results.
     */
    void end_frame() const;
    /** @brief Flushes any frame waiting for GPU data and closes the file;
     * idempotent. */
    void finish() const;
    /** @brief Binds the profiler to the calling thread and shares it with the
     * worker threads. */
    void bind() const;

  private:
    std::uint64_t token_{};
};

/**
 * @brief Unbinds the profiler from the calling thread and the workers.
 */
void unbind_profiler() noexcept;
/**
 * @brief Reports whether a profiler is bound to the calling thread.
 * @return True from bind until unbind, with a frame open or not.
 */
[[nodiscard]] bool profiler_bound() noexcept;
/**
 * @brief Reads the frame number of the bound profiler.
 * @return Index of its most recently opened frame, 0 when none is bound.
 */
[[nodiscard]] std::uint64_t profile_frame_index() noexcept;
/** @brief Holds the bound profiler's open frame until its GPU results arrive.
 */
void profile_expect_gpu() noexcept;
/**
 * @brief Attaches GPU zones and counters to the frame awaiting them and writes
 * it.
 * @param frame Frame index the results belong to; ignored if it is not the
 * awaiting one.
 * @param zones GPU zones.
 * @param counters GPU counters.
 */
void profile_submit_gpu(std::uint64_t frame,
                        const std::vector<ProfileZone>& zones,
                        std::span<const ProfileCounter> counters);

/**
 * @brief Opens a CPU zone nested in the innermost open one on the bound
 * profiler.
 * @param name Interned profile name id.
 * @return Zone index, or -1 when no frame is open or the zone limit is
 * reached.
 */
[[nodiscard]] std::int32_t profile_zone_begin(std::uint32_t name) noexcept;
/**
 * @brief Closes a CPU zone if it is the innermost open one.
 * @param zone Index returned by profile_zone_begin.
 */
void profile_zone_end(std::int32_t zone) noexcept;
/**
 * @brief Reopens a previously suspended zone as the innermost one.
 * @param zone Index returned by profile_zone_begin; ignored when out of range.
 */
void profile_zone_resume(std::int32_t zone) noexcept;
/**
 * @brief Closes a zone temporarily, adding to its duration.
 * @param zone Innermost open zone index.
 * @param elapsed_ms Time to add to the zone's duration.
 */
void profile_zone_suspend(std::int32_t zone, double elapsed_ms) noexcept;
/**
 * @brief Measures time since the open frame began.
 * @return Milliseconds elapsed, 0 when no frame is open.
 */
[[nodiscard]] double profile_now_ms() noexcept;

/**
 * @brief Maps a name to a stable id, registering it on first sight.
 * @param text Name text.
 * @return The id; the same text always yields the same id.
 */
[[nodiscard]] std::uint32_t intern_profile_name(std::string_view text);

} // namespace voxel
