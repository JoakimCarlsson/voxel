#include "app/editor_app.hpp"
#include "player/player_app.hpp"

#include <charconv>
#include <cstdint>
#include <cstdio>
#include <exception>
#include <filesystem>
#include <span>
#include <string>
#include <string_view>
#include <voxel/engine.hpp>

namespace {

struct Arguments {
    std::filesystem::path project;
    std::string scene;
    std::uintptr_t embed_handle{};
    bool play{false};
};

[[nodiscard]] Arguments read_arguments(int argc, char** argv) {
    const std::span<char*> values{argv, static_cast<std::size_t>(argc)};
    Arguments arguments;
    for (std::size_t index = 1; index < values.size(); ++index) {
        const std::string_view name{values[index]};
        if (name == "--play") {
            arguments.play = true;
            continue;
        }
        if (index + 1 >= values.size()) {
            if (!name.empty() && name.front() != '-') {
                arguments.project = name;
            }
            continue;
        }
        const std::string_view value{values[index + 1]};
        if (name == "--project") {
            arguments.project = value;
            ++index;
        } else if (name == "--scene") {
            arguments.scene = value;
            ++index;
        } else if (name == "--wid") {
            std::uintptr_t handle = 0;
            const std::from_chars_result parsed = std::from_chars(
                value.data(), value.data() + value.size(), handle);
            if (parsed.ec == std::errc{}) {
                arguments.embed_handle = handle;
            }
            ++index;
        } else if (!name.empty() && name.front() != '-') {
            arguments.project = name;
        }
    }
    return arguments;
}

} // namespace

int main(int argc, char** argv) {
    try {
        const Arguments arguments = read_arguments(argc, argv);
        if (arguments.play) {
            voxel::editor::PlayerApp app{voxel::editor::PlayerOptions{
                arguments.project, arguments.scene}};
            const voxel::WindowConfig window{.title = "Voxel Player",
                                             .width = 1280,
                                             .height = 720,
                                             .embed_handle =
                                                 arguments.embed_handle};
            return voxel::run(app, window);
        }

        voxel::editor::EditorApp app{arguments.project};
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
