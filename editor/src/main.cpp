#include "app/editor_app.hpp"

#include <cstdio>
#include <exception>
#include <filesystem>
#include <span>
#include <string_view>
#include <voxel/engine.hpp>

namespace {

/**
 * @brief Finds the project directory on the command line.
 * @param argc Argument count.
 * @param argv Arguments.
 * @return The first argument not starting with a dash, or an empty path.
 */
[[nodiscard]] std::filesystem::path project_argument(int argc, char** argv) {
    const std::span<char*> values{argv, static_cast<std::size_t>(argc)};
    for (std::size_t index = 1; index < values.size(); ++index) {
        const std::string_view value{values[index]};
        if (!value.empty() && value.front() != '-') {
            return value;
        }
    }
    return {};
}

} // namespace

/**
 * @brief Starts the editor in a maximized window and runs it until it exits.
 * @param argc Argument count.
 * @param argv Arguments; the first non-option one names the project to open.
 * @return The run exit code, or 1 when an exception escapes.
 */
int main(int argc, char** argv) {
    try {
        voxel::editor::EditorApp app{project_argument(argc, argv)};
        voxel::RunOptions options = voxel::parse_run_options(argc, argv);
        options.window.title = "Voxel Editor";
        options.window.width = 1600;
        options.window.height = 900;
        options.window.mode = voxel::WindowMode::Maximized;
        options.window.embed_host = true;
        return voxel::run(app, options);
    } catch (const std::exception& error) {
        std::fprintf(stderr, "%s\n", error.what());
        return 1;
    }
}
