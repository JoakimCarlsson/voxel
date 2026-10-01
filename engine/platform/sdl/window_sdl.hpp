#pragma once

#include <SDL3/SDL_events.h>
#include <voxel/input.hpp>
#include <voxel/window.hpp>

struct SDL_Window;

namespace voxel {

/** An SDL3 window with Vulkan support; owns SDL video initialisation. */
class WindowSdl final {
  public:
    /**
     * @brief Initialises SDL video and creates the window.
     * @throws std::runtime_error If the size is not positive or SDL fails.
     */
    explicit WindowSdl(const WindowConfig& config);
    /** @brief Destroys the window and shuts SDL down. */
    ~WindowSdl();

    WindowSdl(const WindowSdl&) = delete;
    WindowSdl& operator=(const WindowSdl&) = delete;

    /** @brief Returns the underlying SDL window. */
    [[nodiscard]] SDL_Window* native_handle() const noexcept;
    /** @brief Pops a pending event without blocking; false if none. */
    [[nodiscard]] bool poll_event(SDL_Event& event) const noexcept;
    /** @brief Waits up to timeout_ms milliseconds for an event; false on
     * timeout. */
    [[nodiscard]] bool wait_event(SDL_Event& event,
                                  int timeout_ms) const noexcept;
    /** @brief Applies relative mode and grab for a mouse mode; true if both
     * succeed. */
    bool set_mouse_mode(MouseMode mode) const noexcept;
    /** @brief Starts or stops text input events. */
    void set_text_input(bool enabled) const noexcept;
    /** @brief Gets the window size in screen coordinates; false on failure. */
    [[nodiscard]] bool size(int& width, int& height) const noexcept;
    /** @brief Gets the window size in pixels; false on failure. */
    [[nodiscard]] bool drawable_size(int& width, int& height) const noexcept;

  private:
    SDL_Window* window_{};
};

} // namespace voxel
