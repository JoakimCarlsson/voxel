#pragma once

#include <cstdint>
#include <string_view>

namespace voxel {

class ProfileName final {
  public:
    explicit ProfileName(std::string_view text);

    [[nodiscard]] std::uint32_t id() const noexcept {
        return id_;
    }

  private:
    std::uint32_t id_{};
};

class ProfileScope final {
  public:
    explicit ProfileScope(const ProfileName& name) noexcept;
    ~ProfileScope();

    ProfileScope(const ProfileScope&) = delete;
    ProfileScope& operator=(const ProfileScope&) = delete;
    ProfileScope(ProfileScope&&) = delete;
    ProfileScope& operator=(ProfileScope&&) = delete;

  private:
    std::int32_t zone_{-1};
};

[[nodiscard]] bool profiling() noexcept;
void profile_counter(const ProfileName& name, double value);
void profile_counter(std::string_view name, double value);
void profile_thread_name(std::string_view name);

} // namespace voxel
