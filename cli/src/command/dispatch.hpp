#pragma once

#include "command/context.hpp"
#include "command/table.hpp"
#include "output/result.hpp"

#include <filesystem>
#include <optional>
#include <span>
#include <string>
#include <vector>

namespace voxel::cli {

struct Execution {
    OpResult result;
    Options options;
};

struct Resolved {
    const CommandSpec* command{};
    Invocation call;
    std::optional<Failure> failure;
};

[[nodiscard]] Resolved resolve_command(std::span<const std::string> tokens);

[[nodiscard]] OpResult run_line(Context& context,
                                std::span<const std::string> tokens);

[[nodiscard]] Execution execute(std::span<const std::string> arguments,
                                const std::filesystem::path& working_directory,
                                bool interactive,
                                const Context::Listener& listener = {});

} // namespace voxel::cli
