#pragma once

#include "command/context.hpp"
#include "command/table.hpp"
#include "output/result.hpp"

#include <filesystem>
#include <span>
#include <string>
#include <vector>

namespace voxel::cli {

struct Execution {
    OpResult result;
    Options options;
};

[[nodiscard]] Execution execute(std::span<const std::string> arguments,
                                const std::filesystem::path& working_directory,
                                bool interactive,
                                const Context::Listener& listener = {});

} // namespace voxel::cli
