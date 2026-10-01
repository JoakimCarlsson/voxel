#pragma once

#include <cstdint>
#include <filesystem>
#include <span>
#include <voxel/app.hpp>
#include <voxel/window.hpp>

namespace voxel {

/** @brief Startup options of the engine loop. */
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

/**
 * @brief Parses command line arguments into run options.
 * @param argc Argument count.
 * @param argv Argument values.
 * @return The options.
 */
[[nodiscard]] RunOptions parse_run_options(int argc, char** argv);

/**
 * @brief Runs the engine loop with default options.
 * @param app Application to drive.
 * @return Process exit code, nonzero on failure.
 */
[[nodiscard]] int run(App& app);
/**
 * @brief Runs the engine loop with a window configuration.
 * @param app Application to drive.
 * @param window Window configuration.
 * @return Process exit code, nonzero on failure.
 */
[[nodiscard]] int run(App& app, const WindowConfig& window);
/**
 * @brief Runs the engine loop with explicit options.
 * @param app Application to drive.
 * @param options Run options.
 * @return Process exit code, nonzero on failure.
 */
[[nodiscard]] int run(App& app, const RunOptions& options);

} // namespace voxel
