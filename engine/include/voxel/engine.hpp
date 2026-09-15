#pragma once

#include <cstdint>
#include <filesystem>
#include <voxel/app.hpp>
#include <voxel/window.hpp>

namespace voxel {

struct RunOptions {
    WindowConfig window{};
    std::filesystem::path project_root;
    std::filesystem::path startup_scene;
    std::filesystem::path screenshot;
    std::uint64_t screenshot_frame{};
    bool quit_after_screenshot{true};
};

[[nodiscard]] int run(App& app);
[[nodiscard]] int run(App& app, const WindowConfig& window);
[[nodiscard]] int run(App& app, const RunOptions& options);

} // namespace voxel
