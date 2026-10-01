#include "metadata.hpp"

#include <array>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <ctime>
#include <fstream>
#include <memory>
#include <string_view>
#include <thread>
#include <vector>
#include <voxel/desktop.hpp>
#include <voxel/process.hpp>

namespace voxel::bench {

namespace {

/**
 * Runs git in a directory and returns its trimmed output, or an empty string
 * when it cannot start.
 */
std::string git_output(const std::string& directory,
                       std::vector<std::string> arguments) {
    ProcessConfig config;
    config.executable = "git";
    config.arguments = {"-C", directory};
    for (std::string& argument : arguments) {
        config.arguments.push_back(std::move(argument));
    }
    Process process{config};
    if (!process.started()) {
        return {};
    }
    std::string result;
    while (!process.exit_code().has_value()) {
        result += process.take_output();
        std::this_thread::sleep_for(std::chrono::milliseconds{5});
    }
    process.drain();
    result += process.take_output();
    while (!result.empty() &&
           (result.back() == '\n' || result.back() == '\r')) {
        result.pop_back();
    }
    return result;
}

/** Returns the CPU model name from /proc/cpuinfo, or "unknown". */
std::string cpu_model() {
    std::ifstream file{"/proc/cpuinfo"};
    std::string line;
    while (std::getline(file, line)) {
        if (line.starts_with("model name")) {
            const std::size_t colon = line.find(':');
            return colon == std::string::npos ? line : line.substr(colon + 2);
        }
    }
    return "unknown";
}

/** Escapes quotes and backslashes for a JSON string. */
std::string quoted(const std::string& text) {
    std::string result;
    for (const char c : text) {
        if (c == '"' || c == '\\') {
            result += '\\';
        }
        result += c;
    }
    return result;
}

/**
 * Appends "name before -> after" to the text when the values differ.
 */
void note_difference(std::string& text, std::string_view name, double before,
                     double after) {
    if (std::abs(before - after) > 0.01) {
        char item[96];
        std::snprintf(item, sizeof item, "%s%.*s %g -> %g",
                      text.empty() ? "" : ", ", static_cast<int>(name.size()),
                      name.data(), before, after);
        text += item;
    }
}

} // namespace

RunMetadata collect_metadata() {
    RunMetadata metadata;
    const std::string directory = executable_path().parent_path().string();
    metadata.commit = git_output(directory, {"rev-parse", "--short", "HEAD"});
    metadata.dirty = !git_output(directory, {"status", "--porcelain"}).empty();
    const std::time_t now = std::time(nullptr);
    std::array<char, 32> stamp{};
    std::strftime(stamp.data(), stamp.size(), "%Y-%m-%d %H:%M:%S",
                  std::localtime(&now));
    metadata.date = stamp.data();
    metadata.cpu = cpu_model();
    return metadata;
}

std::string metadata_json(const RunMetadata& metadata) {
    char numbers[384];
    std::snprintf(numbers, sizeof numbers,
                  "\"width\": %u, \"height\": %u, \"threads\": %u, "
                  "\"lanes\": %u, \"stage_frames\": %u, \"repeats\": %u, "
                  "\"budget_ms\": %.3f, \"headless\": %s",
                  metadata.width, metadata.height, metadata.threads,
                  metadata.lanes, metadata.stage_frames, metadata.repeats,
                  metadata.budget_ms, metadata.headless ? "true" : "false");
    return "{\"commit\": \"" + quoted(metadata.commit) +
           "\", \"dirty\": " + (metadata.dirty ? "true" : "false") +
           ", \"date\": \"" + quoted(metadata.date) + "\", \"cpu\": \"" +
           quoted(metadata.cpu) + "\", " + numbers + "}";
}

std::string metadata_differences(const RunMetadata& baseline,
                                 const RunMetadata& current) {
    std::string text;
    note_difference(text, "width", baseline.width, current.width);
    note_difference(text, "height", baseline.height, current.height);
    note_difference(text, "threads", baseline.threads, current.threads);
    note_difference(text, "lanes", baseline.lanes, current.lanes);
    note_difference(text, "stage_frames", baseline.stage_frames,
                    current.stage_frames);
    note_difference(text, "budget_ms", baseline.budget_ms, current.budget_ms);
    if (baseline.cpu != current.cpu) {
        text += std::string{text.empty() ? "" : ", "} + "cpu \"" +
                baseline.cpu + "\" -> \"" + current.cpu + "\"";
    }
    return text;
}

} // namespace voxel::bench
