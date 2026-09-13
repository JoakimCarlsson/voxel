#include "app/editor_app.hpp"

#include <cstdio>
#include <exception>
#include <filesystem>
#include <span>
#include <string_view>
#include <voxel/engine.hpp>

int main(int argc, char** argv) {
    try {
        const std::span<char*> arguments{argv, static_cast<std::size_t>(argc)};
        std::filesystem::path project;
        for (std::size_t index = 1; index < arguments.size(); ++index) {
            const std::string_view value{arguments[index]};
            if (!value.empty() && value.front() != '-') {
                project = value;
                break;
            }
        }

        voxel::editor::EditorApp app{std::move(project)};
        const voxel::WindowConfig window{.title = "Voxel Editor",
                                         .width = 1600,
                                         .height = 900,
                                         .mode = voxel::WindowMode::Maximized};
        return voxel::run(app, window);
    } catch (const std::exception& error) {
        std::fprintf(stderr, "%s\n", error.what());
        return 1;
    }
}
