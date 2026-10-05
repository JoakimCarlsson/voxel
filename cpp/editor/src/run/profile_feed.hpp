#pragma once

#include <cstddef>
#include <cstdint>
#include <filesystem>
#include <memory>
#include <string>
#include <voxel/profile_capture.hpp>

namespace voxel::editor {

/** @brief The profile capture shown in the Profiler panel, either followed live
 * from a running game or loaded from a file. */
class ProfileFeed final {
  public:
    /** @brief Number of frames kept while following a live capture. */
    static constexpr std::size_t live_frame_limit = 3600;

    /** @brief Creates an empty feed. */
    ProfileFeed();

    /**
     * @brief Starts following a capture file the game is about to write,
     * discarding any previous file and data.
     * @param path Capture file.
     */
    void follow(const std::filesystem::path& path);
    /**
     * @brief Loads a complete capture file, replacing the current data; a
     * failure is kept in error.
     * @param path Capture file.
     */
    void load(const std::filesystem::path& path);
    /** @brief Stops reading appended data while keeping what was read. */
    void stop_following() noexcept;
    /** @brief Discards the captured data; a loaded file's path is forgotten
     * too. */
    void clear();
    /** @brief Reads data appended to the followed file since the last call. */
    void poll();

    /** @brief Returns the capture read so far. */
    [[nodiscard]] const ProfileCapture& capture() const noexcept;
    /** @brief Returns the load error, or else the reader's parse error; empty
     * when none. */
    [[nodiscard]] const std::string& error() const noexcept;
    /** @brief Returns the followed or loaded file path. */
    [[nodiscard]] const std::filesystem::path& path() const noexcept {
        return path_;
    }
    /** @brief Tells whether a live capture is being followed. */
    [[nodiscard]] bool following() const noexcept {
        return following_;
    }
    /** @brief Returns a counter that changes whenever the capture changes. */
    [[nodiscard]] std::uint64_t revision() const noexcept {
        return revision_;
    }

  private:
    /** @brief Feeds the reader with the bytes appended to the file, restarting
     * when the file shrank, and bumps the revision when frames changed. */
    void read_appended();

    std::unique_ptr<ProfileCaptureReader> reader_;
    std::filesystem::path path_;
    std::string load_error_;
    std::uintmax_t offset_{};
    std::uint64_t revision_{};
    bool following_{false};
};

} // namespace voxel::editor
