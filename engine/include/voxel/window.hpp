#pragma once

#include <cstdint>

namespace voxel {

/** @brief How the window occupies the display. */
enum class WindowMode : std::uint8_t { Windowed, Maximized, Fullscreen };

/** @brief Creation parameters for the engine window. */
struct WindowConfig {
    const char* title{"Voxel"};
    int width{1152};
    int height{648};
    WindowMode mode{WindowMode::Windowed};
    bool resizable{true};
    bool borderless{false};
    bool always_on_top{false};
    std::uintptr_t embed_handle{};
    bool embed_host{false};
};

} // namespace voxel
