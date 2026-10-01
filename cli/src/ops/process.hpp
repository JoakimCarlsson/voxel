#pragma once

#include <filesystem>
#include <functional>
#include <string>
#include <string_view>
#include <vector>
#include <voxel/process.hpp>

namespace voxel::cli {

/**
 * @brief The outcome of a child process: whether it started, its exit code and
 * its combined output.
 */
struct CommandOutput {
    bool started{false};
    int exit_code{1};
    std::string output;

    /** @brief Reports whether the process started and exited with code zero. */
    [[nodiscard]] bool ok() const noexcept {
        return started && exit_code == 0;
    }
};

/** @brief Receives output chunks as a child process produces them. */
using OutputSink = std::function<void(std::string_view)>;

/**
 * @brief Runs a child process to completion, forwarding its output as it
 * arrives.
 * @param config The process to start.
 * @param sink Receives each chunk of output; may be empty.
 * @return The exit code and all output; when the process cannot start, started
 * is false and output holds the reason.
 */
[[nodiscard]] CommandOutput run_process(const ProcessConfig& config,
                                        const OutputSink& sink = {});

/**
 * @brief Runs git in a directory.
 * @param root The working directory.
 * @param arguments The git arguments.
 * @return The process outcome.
 */
[[nodiscard]] CommandOutput run_git(const std::filesystem::path& root,
                                    std::vector<std::string> arguments);
/**
 * @brief Reports whether a directory is inside a git work tree.
 * @param root The directory to test.
 */
[[nodiscard]] bool git_available(const std::filesystem::path& root);
/**
 * @brief Returns the directory's path relative to its git work tree root.
 * @param root The directory.
 * @return The prefix with a trailing slash, or empty at the work tree root or
 * on failure.
 */
[[nodiscard]] std::string git_prefix(const std::filesystem::path& root);

} // namespace voxel::cli
