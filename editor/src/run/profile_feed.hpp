#pragma once

#include <cstddef>
#include <cstdint>
#include <filesystem>
#include <memory>
#include <string>
#include <voxel/profile_capture.hpp>

namespace voxel::editor {

class ProfileFeed final {
  public:
    static constexpr std::size_t live_frame_limit = 3600;

    ProfileFeed();

    void follow(const std::filesystem::path& path);
    void load(const std::filesystem::path& path);
    void stop_following() noexcept;
    void clear();
    void poll();

    [[nodiscard]] const ProfileCapture& capture() const noexcept;
    [[nodiscard]] const std::string& error() const noexcept;
    [[nodiscard]] const std::filesystem::path& path() const noexcept {
        return path_;
    }
    [[nodiscard]] bool following() const noexcept {
        return following_;
    }
    [[nodiscard]] std::uint64_t revision() const noexcept {
        return revision_;
    }

  private:
    void read_appended();

    std::unique_ptr<ProfileCaptureReader> reader_;
    std::filesystem::path path_;
    std::string load_error_;
    std::uintmax_t offset_{};
    std::uint64_t revision_{};
    bool following_{false};
};

} // namespace voxel::editor
