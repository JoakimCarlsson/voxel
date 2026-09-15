#pragma once

#include "output/result.hpp"
#include "output/value.hpp"

#include <cstdint>
#include <filesystem>
#include <optional>
#include <string>
#include <vector>

namespace voxel::cli {

struct SessionEntry {
    std::string name;
    std::string endpoint;
    std::uint64_t pid{};
    std::string project;
};

[[nodiscard]] std::filesystem::path
session_file(const std::filesystem::path& root);

[[nodiscard]] std::vector<SessionEntry>
find_sessions(const std::filesystem::path& root);

struct Reply {
    bool ok{false};
    Value value{};
    std::string error;
};

[[nodiscard]] Reply ask_session(const SessionEntry& session,
                                const Value& request);

[[nodiscard]] std::optional<SessionEntry>
choose_session(const std::filesystem::path& root, const std::string& wanted,
               Failure& failure);

} // namespace voxel::cli
