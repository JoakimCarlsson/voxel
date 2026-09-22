#pragma once

#include <SDL3/SDL_events.h>
#include <voxel/input.hpp>
#include <voxel/window.hpp>

struct SDL_Window;

namespace voxel {

class WindowSdl final {
  public:
    explicit WindowSdl(const WindowConfig& config);
    ~WindowSdl();

    WindowSdl(const WindowSdl&) = delete;
    WindowSdl& operator=(const WindowSdl&) = delete;

    [[nodiscard]] SDL_Window* native_handle() const noexcept;
    [[nodiscard]] bool poll_event(SDL_Event& event) const noexcept;
    [[nodiscard]] bool wait_event(SDL_Event& event,
                                  int timeout_ms) const noexcept;
    bool set_mouse_mode(MouseMode mode) const noexcept;
    void set_text_input(bool enabled) const noexcept;
    [[nodiscard]] bool size(int& width, int& height) const noexcept;
    [[nodiscard]] bool drawable_size(int& width, int& height) const noexcept;

  private:
    SDL_Window* window_{};
};

} // namespace voxel
