#pragma once

#include "output/result.hpp"
#include "output/value.hpp"

#include <cstdint>
#include <filesystem>
#include <optional>
#include <string>
#include <vector>

namespace voxel::cli {

/** @brief A running editor that accepts attached commands. */
struct SessionEntry {
    std::string name;
    std::string endpoint;
    std::uint64_t pid{};
    std::string project;
};

/**
 * @brief Returns the file where an editor announces its session for a project.
 * @param root The project root.
 */
[[nodiscard]] std::filesystem::path
session_file(const std::filesystem::path& root);

/**
 * @brief Finds the live editor sessions of a project, removing a stale
 * announcement.
 * @param root The project root.
 * @return The sessions, at most one.
 */
[[nodiscard]] std::vector<SessionEntry>
find_sessions(const std::filesystem::path& root);

/** @brief An editor's answer to a request. */
struct Reply {
    bool ok{false};
    Value value{};
    std::string error;
};

/**
 * @brief Sends one request to an editor session and waits for its reply.
 * @param session The session to ask.
 * @param request The request object.
 * @return The reply; on failure ok is false and error says why.
 */
[[nodiscard]] Reply ask_session(const SessionEntry& session,
                                const Value& request);

/**
 * @brief Selects the editor session to attach to.
 * @param root The project root.
 * @param wanted The session name, or empty for any.
 * @param failure Receives the reason when no session matches.
 * @return The session, or an empty optional on failure.
 */
[[nodiscard]] std::optional<SessionEntry>
choose_session(const std::filesystem::path& root, const std::string& wanted,
               Failure& failure);

} // namespace voxel::cli
