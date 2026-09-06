#include "platform/sdl/window_sdl.hpp"

#include <SDL3/SDL.h>
#include <stdexcept>
#include <string>

namespace voxel {

WindowSdl::WindowSdl() {
    if (!SDL_Init(SDL_INIT_VIDEO)) {
        throw std::runtime_error{SDL_GetError()};
    }

    constexpr SDL_WindowFlags flags = SDL_WINDOW_VULKAN | SDL_WINDOW_RESIZABLE |
                                      SDL_WINDOW_HIGH_PIXEL_DENSITY;
    window_ = SDL_CreateWindow("Voxel", 1280, 720, flags);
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

bool WindowSdl::drawable_size(int& width, int& height) const noexcept {
    return SDL_GetWindowSizeInPixels(window_, &width, &height);
}

} // namespace voxel
