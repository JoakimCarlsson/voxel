#pragma once

#include <cstdint>
#include <filesystem>
#include <span>
#include <voxel/app.hpp>
#include <voxel/window.hpp>

namespace voxel {

struct RunOptions {
    WindowConfig window{};
    std::filesystem::path project_root;
    std::filesystem::path startup_scene;
    std::filesystem::path screenshot;
    std::uint64_t screenshot_frame{};
    std::uint64_t max_frames{};
    std::filesystem::path profile;
    std::uint64_t profile_warmup{};
    bool quit_after_screenshot{true};
    bool headless{};
    bool vsync{true};
    bool fixed_frame_time{};
};

[[nodiscard]] RunOptions parse_run_options(int argc, char** argv);

[[nodiscard]] int run(App& app);
[[nodiscard]] int run(App& app, const WindowConfig& window);
[[nodiscard]] int run(App& app, const RunOptions& options);

} // namespace voxel
