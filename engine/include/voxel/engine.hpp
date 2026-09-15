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

[[nodiscard]] int run(App& app);
[[nodiscard]] int run(App& app, const WindowConfig& window);
[[nodiscard]] int run(App& app, const RunOptions& options);

} // namespace voxel
