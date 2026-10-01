#include "platform/sdl/window_sdl.hpp"

#include <SDL3/SDL.h>
#include <stdexcept>
#include <string>

#if defined(_WIN32)
#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#endif

#if defined(VOXEL_X11)
#include <X11/Xatom.h>
#include <X11/Xlib.h>
#include <array>
#include <cstring>
#include <string_view>
#include <unistd.h>
#endif

namespace voxel {
namespace {

/**
 * @brief Parents the window to a foreign native window so it embeds in a host.
 * @param window The SDL window to reparent.
 * @param owner Native handle of the host window; 0 leaves the window alone.
 */
void adopt_embed_owner(SDL_Window* window, std::uintptr_t owner) {
#if defined(_WIN32)
    if (owner == 0) {
        return;
    }
    auto* handle = static_cast<HWND>(
        SDL_GetPointerProperty(SDL_GetWindowProperties(window),
                               SDL_PROP_WINDOW_WIN32_HWND_POINTER, nullptr));
    if (handle == nullptr) {
        return;
    }
    static_cast<void>(ShowWindow(handle, SW_HIDE));
    LONG_PTR extended = GetWindowLongPtrW(handle, GWL_EXSTYLE);
    extended &= ~static_cast<LONG_PTR>(WS_EX_APPWINDOW);
    extended |= static_cast<LONG_PTR>(WS_EX_TOOLWINDOW);
    static_cast<void>(SetWindowLongPtrW(handle, GWL_EXSTYLE, extended));
    static_cast<void>(SetWindowLongPtrW(handle, GWLP_HWNDPARENT,
                                        static_cast<LONG_PTR>(owner)));
    static_cast<void>(ShowWindow(handle, SW_SHOWNA));
#elif defined(VOXEL_X11)
    if (owner == 0) {
        return;
    }
    const char* driver = SDL_GetCurrentVideoDriver();
    if (driver == nullptr || std::string_view{driver} != "x11") {
        return;
    }
    const SDL_PropertiesID properties = SDL_GetWindowProperties(window);
    auto* display = static_cast<Display*>(SDL_GetPointerProperty(
        properties, SDL_PROP_WINDOW_X11_DISPLAY_POINTER, nullptr));
    const auto handle = static_cast<::Window>(SDL_GetNumberProperty(
        properties, SDL_PROP_WINDOW_X11_WINDOW_NUMBER, 0));
    if (display == nullptr || handle == 0) {
        return;
    }
    const unsigned long identity = static_cast<unsigned long>(getpid());
    std::array<unsigned char, sizeof(identity)> bytes{};
    std::memcpy(bytes.data(), &identity, sizeof(identity));
    XChangeProperty(display, handle, XInternAtom(display, "_NET_WM_PID", 0),
                    XA_CARDINAL, 32, PropModeReplace, bytes.data(), 1);
    XReparentWindow(display, handle, static_cast<::Window>(owner), 0, 0);
    XMapWindow(display, handle);
    static_cast<void>(XFlush(display));
#else
    static_cast<void>(window);
    static_cast<void>(owner);
#endif
}

/** @brief Prefers the X11 video driver when embedding, unless the user chose
 * one. */
void prefer_embedding_driver(const WindowConfig& config) {
#if defined(VOXEL_X11)
    if (!config.embed_host && config.embed_handle == 0) {
        return;
    }
    if (SDL_getenv("SDL_VIDEODRIVER") != nullptr ||
        SDL_getenv("DISPLAY") == nullptr) {
        return;
    }
    static_cast<void>(SDL_SetHint(SDL_HINT_VIDEO_DRIVER, "x11,wayland"));
#else
    static_cast<void>(config);
#endif
}

/** @brief Builds the SDL window flags for a window configuration. */
SDL_WindowFlags window_flags(const WindowConfig& config) {
    SDL_WindowFlags flags = SDL_WINDOW_VULKAN | SDL_WINDOW_HIGH_PIXEL_DENSITY;
    if (config.resizable) {
        flags |= SDL_WINDOW_RESIZABLE;
    }
    if (config.borderless || config.embed_handle != 0) {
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

    prefer_embedding_driver(config);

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

    adopt_embed_owner(window_, config.embed_handle);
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

void WindowSdl::set_text_input(bool enabled) const noexcept {
    if (enabled) {
        static_cast<void>(SDL_StartTextInput(window_));
    } else {
        static_cast<void>(SDL_StopTextInput(window_));
    }
}

bool WindowSdl::size(int& width, int& height) const noexcept {
    return SDL_GetWindowSize(window_, &width, &height);
}

bool WindowSdl::drawable_size(int& width, int& height) const noexcept {
    return SDL_GetWindowSizeInPixels(window_, &width, &height);
}

} // namespace voxel
