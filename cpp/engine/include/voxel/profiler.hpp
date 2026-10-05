#pragma once

#include <cstdint>
#include <string_view>

namespace voxel {

/** @brief An interned zone or counter name that resolves to a stable id. */
class ProfileName final {
  public:
    /** @brief Interns the text in the process-wide name table. */
    explicit ProfileName(std::string_view text);

    /** @return The id of the interned name. */
    [[nodiscard]] std::uint32_t id() const noexcept {
        return id_;
    }

  private:
    std::uint32_t id_{};
};

/** @brief Records a CPU zone from construction to destruction while profiling.
 */
class ProfileScope final {
  public:
    /** @brief Begins a zone when a profiler is recording on this or a worker
     * thread. */
    explicit ProfileScope(const ProfileName& name) noexcept;
    /** @brief Ends the zone begun by the constructor, if any. */
    ~ProfileScope();

    /** @brief Copying is disabled. */
    ProfileScope(const ProfileScope&) = delete;
    /** @brief Copy assignment is disabled. */
    ProfileScope& operator=(const ProfileScope&) = delete;
    /** @brief Moving is disabled. */
    ProfileScope(ProfileScope&&) = delete;
    /** @brief Move assignment is disabled. */
    ProfileScope& operator=(ProfileScope&&) = delete;

  private:
    std::int32_t zone_{-1};
};

/** @return True when a profiler is currently recording. */
[[nodiscard]] bool profiling() noexcept;
/**
 * @brief Records a counter value for the current frame while profiling.
 * @param name Pre-interned counter name.
 * @param value Value to record.
 */
void profile_counter(const ProfileName& name, double value);
/**
 * @brief Records a counter value for the current frame while profiling.
 * @param name Counter name, interned on each call.
 * @param value Value to record.
 */
void profile_counter(std::string_view name, double value);
/** @brief Labels the calling thread in captured worker zones. */
void profile_thread_name(std::string_view name);

} // namespace voxel
