#pragma once

#include "output/result.hpp"

#include <cstdint>
#include <filesystem>
#include <optional>

namespace voxel::cli {

/**
 * @brief Returns the lock file of a project.
 * @param root The project root.
 */
[[nodiscard]] std::filesystem::path
project_lock_path(const std::filesystem::path& root);

/**
 * @brief Holds the lock file that keeps two writing voxel processes out of one
 * project.
 */
class ProjectLock final {
  public:
    /** @brief Creates a lock that is not held. */
    ProjectLock() = default;
    /** @brief Releases the lock if held. */
    ~ProjectLock();

    /** @brief Locks are not movable. */
    ProjectLock(ProjectLock&&) = delete;
    /** @brief Locks are not move assignable. */
    ProjectLock& operator=(ProjectLock&&) = delete;
    /** @brief Locks are not copyable. */
    ProjectLock(const ProjectLock&) = delete;
    /** @brief Locks are not copy assignable. */
    ProjectLock& operator=(const ProjectLock&) = delete;

    /**
     * @brief Takes the project's lock, replacing a lock left by a process that
     * has exited.
     * @param root The project root.
     * @return A Locked failure when a live process holds it, or an empty
     * optional on success.
     */
    [[nodiscard]] std::optional<Failure>
    acquire(const std::filesystem::path& root);
    /** @brief Removes the lock file if this object holds it. */
    void release();
    /** @brief Reports whether this object holds the lock. */
    [[nodiscard]] bool held() const noexcept;

  private:
    std::filesystem::path path_;
    bool held_{false};
};

/** @brief Returns the identifier of the running process. */
[[nodiscard]] std::uint64_t current_process_id() noexcept;
/**
 * @brief Reports whether a process with the identifier is running.
 * @param id The process identifier; zero is never alive.
 */
[[nodiscard]] bool process_alive(std::uint64_t id) noexcept;

} // namespace voxel::cli
