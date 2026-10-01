#include "ops/process.hpp"

#include <chrono>
#include <thread>
#include <utility>

namespace voxel::cli {
namespace {

/**
 * @brief Removes trailing newlines, carriage returns and spaces.
 * @param text The text to trim.
 */
[[nodiscard]] std::string_view trimmed(std::string_view text) noexcept {
    while (!text.empty() &&
           (text.back() == '\n' || text.back() == '\r' || text.back() == ' ')) {
        text.remove_suffix(1);
    }
    return text;
}

} // namespace

CommandOutput run_process(const ProcessConfig& config, const OutputSink& sink) {
    CommandOutput result;
    Process process{config};
    if (!process.started()) {
        result.output = process.error();
        return result;
    }
    result.started = true;
    while (process.running()) {
        std::string chunk = process.take_output();
        if (chunk.empty()) {
            std::this_thread::sleep_for(std::chrono::milliseconds{5});
            continue;
        }
        if (sink) {
            sink(chunk);
        }
        result.output += chunk;
    }
    process.drain();
    std::string tail = process.take_output();
    if (!tail.empty()) {
        if (sink) {
            sink(tail);
        }
        result.output += tail;
    }
    result.exit_code = process.exit_code().value_or(1);
    return result;
}

CommandOutput run_git(const std::filesystem::path& root,
                      std::vector<std::string> arguments) {
    ProcessConfig config;
    config.executable = "git";
    config.arguments = std::move(arguments);
    config.working_directory = root;
    return run_process(config);
}

bool git_available(const std::filesystem::path& root) {
    return run_git(root, {"rev-parse", "--is-inside-work-tree"}).ok();
}

std::string git_prefix(const std::filesystem::path& root) {
    const CommandOutput result = run_git(root, {"rev-parse", "--show-prefix"});
    if (!result.ok()) {
        return {};
    }
    return std::string{trimmed(result.output)};
}

} // namespace voxel::cli
