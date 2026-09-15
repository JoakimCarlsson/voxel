#pragma once

#include "output/result.hpp"

#include <cstdint>
#include <filesystem>
#include <optional>

namespace voxel::cli {

[[nodiscard]] std::filesystem::path
project_lock_path(const std::filesystem::path& root);

class ProjectLock final {
  public:
    ProjectLock() = default;
    ~ProjectLock();

    ProjectLock(ProjectLock&&) = delete;
    ProjectLock& operator=(ProjectLock&&) = delete;
    ProjectLock(const ProjectLock&) = delete;
    ProjectLock& operator=(const ProjectLock&) = delete;

    [[nodiscard]] std::optional<Failure>
    acquire(const std::filesystem::path& root);
    void release();
    [[nodiscard]] bool held() const noexcept;

  private:
    std::filesystem::path path_;
    bool held_{false};
};

[[nodiscard]] std::uint64_t current_process_id() noexcept;
[[nodiscard]] bool process_alive(std::uint64_t id) noexcept;

} // namespace voxel::cli
