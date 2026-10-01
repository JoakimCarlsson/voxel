#pragma once

#include "core/profile_workers.hpp"

#include <chrono>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <filesystem>
#include <optional>
#include <span>
#include <string>
#include <string_view>
#include <utility>
#include <vector>
#include <voxel/profile_capture.hpp>

namespace voxel {

/** Records CPU and GPU zones and counters per frame into a capture file. */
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
    void begin_startup();
    /**
     * @brief Opens a frame.
     * @param index Frame number.
     * @param warmup Whether the frame is flagged as warmup.
     */
    void begin_frame(std::uint64_t index, bool warmup);
    /** @brief Closes the open frame and writes it, or holds it for GPU results.
     */
    void end_frame();
    /** @brief Flushes any frame waiting for GPU data and closes the file;
     * idempotent. */
    void finish();

    /**
     * @brief Reports whether a frame is open.
     * @return True between begin and end of a frame.
     */
    [[nodiscard]] bool in_frame() const noexcept {
        return in_frame_;
    }
    /**
     * @brief Reads the current frame number.
     * @return Index of the most recently opened frame.
     */
    [[nodiscard]] std::uint64_t frame_index() const noexcept {
        return frame_.index;
    }
    /**
     * @brief Measures time since the current frame began.
     * @return Milliseconds elapsed.
     */
    [[nodiscard]] double now_ms() const noexcept;

    /**
     * @brief Opens a CPU zone nested in the innermost open one.
     * @param name Interned profile name id.
     * @return Zone index, or -1 when no frame is open or the zone limit is
     * reached.
     */
    [[nodiscard]] std::int32_t begin_zone(std::uint32_t name) noexcept;
    /**
     * @brief Closes a CPU zone if it is the innermost open one.
     * @param zone Index returned by begin_zone.
     */
    void end_zone(std::int32_t zone) noexcept;
    /**
     * @brief Reopens a previously suspended zone as the innermost one.
     * @param zone Index returned by begin_zone; ignored when out of range.
     */
    void resume_zone(std::int32_t zone) noexcept;
    /**
     * @brief Closes a zone temporarily, adding to its duration.
     * @param zone Innermost open zone index.
     * @param elapsed_ms Time to add to the zone's duration.
     */
    void suspend_zone(std::int32_t zone, double elapsed_ms) noexcept;
    /**
     * @brief Records a counter value in the open frame.
     * @param name Interned profile name id.
     * @param value Counter value.
     */
    void counter(std::uint32_t name, double value);

    /**
     * @brief Opens a zone on the calling non-frame thread.
     * @param name Interned profile name id.
     * @return False when the capture is closed or the zone could not be
     * recorded.
     */
    [[nodiscard]] bool begin_worker_zone(std::uint32_t name) noexcept;
    /** @brief Closes the calling thread's innermost worker zone. */
    void end_worker_zone() noexcept;
    /**
     * @brief Names the calling non-frame thread's stream.
     * @param name Interned profile name id.
     */
    void name_worker_thread(std::uint32_t name);

    /** @brief Holds the open frame until submit_gpu delivers its GPU results.
     */
    void expect_gpu() noexcept;
    /**
     * @brief Attaches GPU zones and counters to the frame awaiting them and
     * writes it.
     * @param frame Frame index the results belong to; ignored if it is not the
     * awaiting one.
     * @param zones GPU zones.
     * @param counters GPU counters.
     */
    void submit_gpu(std::uint64_t frame, std::vector<ProfileZone> zones,
                    std::span<const ProfileCounter> counters);

  private:
    using Clock = std::chrono::steady_clock;

    /**
     * @brief Resets the frame state and starts timing.
     * @param index Frame number.
     */
    void open_frame(std::uint64_t index);
    /**
     * @brief Appends one frame record, preceded by any new names, to the file.
     * @param frame Frame to write.
     * @param kind Record key such as "frame" or "startup".
     */
    void write(const ProfileFrame& frame, std::string_view kind);
    /** @brief Appends records for names interned since the last write. */
    void write_new_names();

    std::FILE* file_{};
    Clock::time_point start_{};
    Clock::time_point frame_start_{};
    ProfileFrame frame_;
    std::optional<ProfileFrame> awaiting_gpu_;
    std::vector<std::int32_t> stack_;
    std::string line_;
    WorkerStreams workers_;
    std::size_t names_written_{};
    bool in_frame_{false};
    bool startup_{false};
    bool expects_gpu_{false};
};

/**
 * @brief Gets the profiler bound to the calling thread.
 * @return The profiler, or null when none is bound.
 */
[[nodiscard]] FrameProfiler* active_profiler() noexcept;
/**
 * @brief Gets the calling thread's profiler only while it has a frame open.
 * @return The profiler, or null when none is bound or no frame is open.
 */
[[nodiscard]] FrameProfiler* recording_profiler() noexcept;
/**
 * @brief Binds a profiler to the calling thread and shares it with worker
 * threads.
 * @param profiler Profiler to bind, or null to unbind.
 */
void set_active_profiler(FrameProfiler* profiler) noexcept;

/**
 * @brief Appends a decimal integer to a string.
 * @param out String appended to.
 * @param value Value to format.
 */
void append_integer(std::string& out, std::int64_t value);
/**
 * @brief Appends a fixed-point decimal to a string.
 * @param out String appended to.
 * @param value Value to format; formatting failure appends "0".
 * @param precision Digits after the decimal point.
 */
void append_fixed(std::string& out, double value, int precision);
/**
 * @brief Encodes text as a JSON string literal.
 * @param text Text to encode.
 * @return The quoted and escaped literal without a trailing newline.
 */
[[nodiscard]] std::string quoted_json(std::string_view text);

/**
 * @brief Maps a name to a stable id, registering it on first sight.
 * @param text Name text.
 * @return The id; the same text always yields the same id.
 */
[[nodiscard]] std::uint32_t intern_profile_name(std::string_view text);
/**
 * @brief Lists registered names from an id onwards.
 * @param first First id to include.
 * @return Names in id order; empty when first is past the end.
 */
[[nodiscard]] std::vector<std::string> profile_names_from(std::size_t first);
/**
 * @brief Looks up the text of a registered name.
 * @param id Name id.
 * @return The text, or an empty string for an unknown id.
 */
[[nodiscard]] std::string profile_name_text(std::uint32_t id);

} // namespace voxel
