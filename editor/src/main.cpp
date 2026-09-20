#include "app/editor_app.hpp"

#include <cstdio>
#include <exception>
#include <filesystem>
#include <span>
#include <string_view>
#include <voxel/engine.hpp>

namespace {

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

int main(int argc, char** argv) {
    try {
        voxel::editor::EditorApp app{project_argument(argc, argv)};
        const voxel::WindowConfig window{.title = "Voxel Editor",
                                         .width = 1600,
                                         .height = 900,
                                         .mode = voxel::WindowMode::Maximized,
                                         .embed_host = true};
        return voxel::run(app, window);
    } catch (const std::exception& error) {
        std::fprintf(stderr, "%s\n", error.what());
        return 1;
    }
}
