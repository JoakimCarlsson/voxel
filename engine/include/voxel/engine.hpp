#pragma once

#include <filesystem>
#include <voxel/app.hpp>
#include <voxel/window.hpp>

namespace voxel {

struct RunOptions {
    WindowConfig window{};
    std::filesystem::path project_root;
    std::filesystem::path startup_scene;
};

struct ToolingRequest {
    bool handled{};
    int exit_code{};
};

[[nodiscard]] int run(App& app);
[[nodiscard]] int run(App& app, const WindowConfig& window);
[[nodiscard]] int run(App& app, const RunOptions& options);
[[nodiscard]] RunOptions parse_run_options(int argc, char** argv);
[[nodiscard]] ToolingRequest run_tooling(int argc, char** argv);

} // namespace voxel
