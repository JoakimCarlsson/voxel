#pragma once

#include <cstdint>
#include <filesystem>
#include <optional>
#include <string>

namespace voxel::authoring {

/** @brief Identity and endpoint of a running editor session, as published in
 * the project state directory. */
struct SessionInfo {
    std::string name;
    std::uint64_t pid{};
    std::uint16_t port{};
    std::string project;
};

/**
 * @brief Returns the path of the session file inside the project's editor state
 * directory.
 * @param root Project root directory.
 */
[[nodiscard]] std::filesystem::path
session_path(const std::filesystem::path& root);

/**
 * @brief Reads the session file of a project.
 * @param root Project root directory.
 * @return The session, or nullopt when the file is missing, malformed or names
 * port 0.
 */
[[nodiscard]] std::optional<SessionInfo>
read_session(const std::filesystem::path& root);

/**
 * @brief Writes the session file, creating the state directory if needed.
 * @param root Project root directory.
 * @param info Session to publish.
 * @return True when the file was written completely.
 */
bool write_session(const std::filesystem::path& root, const SessionInfo& info);

/**
 * @brief Deletes the session file of a project, ignoring any failure.
 * @param root Project root directory.
 */
void remove_session(const std::filesystem::path& root);

/**
 * @brief Tells whether a process with the given id currently exists.
 * @param pid Operating system process id; 0 is never running.
 * @return True when the process is alive (or exists but is not signalable).
 */
[[nodiscard]] bool process_running(std::uint64_t pid) noexcept;

} // namespace voxel::authoring
