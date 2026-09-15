#pragma once

#include <cstdint>
#include <filesystem>
#include <optional>
#include <string>

namespace voxel::authoring {

struct SessionInfo {
    std::string name;
    std::uint64_t pid{};
    std::uint16_t port{};
    std::string project;
};

[[nodiscard]] std::filesystem::path
session_path(const std::filesystem::path& root);

[[nodiscard]] std::optional<SessionInfo>
read_session(const std::filesystem::path& root);

bool write_session(const std::filesystem::path& root, const SessionInfo& info);

void remove_session(const std::filesystem::path& root);

[[nodiscard]] bool process_running(std::uint64_t pid) noexcept;

} // namespace voxel::authoring
