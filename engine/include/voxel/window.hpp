#pragma once

#include <cstdint>

namespace voxel {

enum class WindowMode : std::uint8_t { Windowed, Maximized, Fullscreen };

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
