#pragma once

#include <filesystem>
#include <functional>
#include <string>
#include <string_view>
#include <vector>
#include <voxel/process.hpp>

namespace voxel::cli {

struct CommandOutput {
    bool started{false};
    int exit_code{1};
    std::string output;

    [[nodiscard]] bool ok() const noexcept {
        return started && exit_code == 0;
    }
};

using OutputSink = std::function<void(std::string_view)>;

[[nodiscard]] CommandOutput run_process(const ProcessConfig& config,
                                        const OutputSink& sink = {});

[[nodiscard]] CommandOutput run_git(const std::filesystem::path& root,
                                    std::vector<std::string> arguments);
[[nodiscard]] bool git_available(const std::filesystem::path& root);
[[nodiscard]] std::string git_prefix(const std::filesystem::path& root);

} // namespace voxel::cli
