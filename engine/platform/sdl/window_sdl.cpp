#include "platform/sdl/window_sdl.hpp"

#include <SDL3/SDL.h>
#include <stdexcept>
#include <string>

namespace voxel {
namespace {

SDL_WindowFlags window_flags(const WindowConfig& config) {
    SDL_WindowFlags flags = SDL_WINDOW_VULKAN | SDL_WINDOW_HIGH_PIXEL_DENSITY;
    if (config.resizable) {
        flags |= SDL_WINDOW_RESIZABLE;
    }
    if (config.borderless) {
        flags |= SDL_WINDOW_BORDERLESS;
    }
    if (config.always_on_top) {
        flags |= SDL_WINDOW_ALWAYS_ON_TOP;
    }
    switch (config.mode) {
    case WindowMode::Windowed:
        break;
    case WindowMode::Maximized:
        flags |= SDL_WINDOW_MAXIMIZED;
        break;
    case WindowMode::Fullscreen:
        flags |= SDL_WINDOW_FULLSCREEN;
        break;
    }
    return flags;
}

} // namespace

WindowSdl::WindowSdl(const WindowConfig& config) {
    if (config.width <= 0 || config.height <= 0) {
        throw std::runtime_error{"Window size must be positive"};
    }

    if (!SDL_Init(SDL_INIT_VIDEO)) {
        throw std::runtime_error{SDL_GetError()};
    }

    window_ = SDL_CreateWindow(config.title, config.width, config.height,
                               window_flags(config));
    if (window_ == nullptr) {
        const std::string error{SDL_GetError()};
        SDL_Quit();
        throw std::runtime_error{error};
    }
}

WindowSdl::~WindowSdl() {
    if (window_ != nullptr) {
        SDL_DestroyWindow(window_);
    }
    SDL_Quit();
}

SDL_Window* WindowSdl::native_handle() const noexcept {
    return window_;
}

bool WindowSdl::poll_event(SDL_Event& event) const noexcept {
    return SDL_PollEvent(&event);
}

bool WindowSdl::wait_event(SDL_Event& event, int timeout_ms) const noexcept {
    return SDL_WaitEventTimeout(&event, timeout_ms);
}

bool WindowSdl::set_mouse_mode(MouseMode mode) const noexcept {
    const bool relative = mode == MouseMode::Captured;
    const bool confined = mode != MouseMode::Visible;
    const bool relative_ok = SDL_SetWindowRelativeMouseMode(window_, relative);
    const bool grab_ok = SDL_SetWindowMouseGrab(window_, confined);
    return relative_ok && grab_ok;
}

bool WindowSdl::size(int& width, int& height) const noexcept {
    return SDL_GetWindowSize(window_, &width, &height);
}

bool WindowSdl::drawable_size(int& width, int& height) const noexcept {
    return SDL_GetWindowSizeInPixels(window_, &width, &height);
}

} // namespace voxel
