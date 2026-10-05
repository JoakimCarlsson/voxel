#pragma once

#include "platform/window/window_bridge.hpp"

#include <cstdint>
#include <string>
#include <vector>
#include <voxel/input.hpp>
#include <voxel/math.hpp>
#include <voxel/window.hpp>

namespace voxel {

/** One thing that happened to the window, as the platform layer reports it. */
struct WindowEvent {
    WindowEventKind kind{WindowEventKind::quit};
    PhysicalKey key{PhysicalKey::unknown};
    std::uint32_t character{};
    MouseButton button{MouseButton::left};
    bool pressed{};
    bool repeat{};
    std::uint32_t modifiers{};
    Vec2 position{};
    Vec2 delta{};
    int width{};
    int height{};
    std::string text;
};

/** The sizes and state of a window. */
struct WindowMetrics {
    int width{};
    int height{};
    int pixel_width{};
    int pixel_height{};
    float scale{1.0F};
    bool focused{};
    bool minimized{};
};

/**
 * A window over winit, owned through the Rust window crate. It owns the event
 * loop, which the frame loop pumps from the thread that created the window.
 */
class Window final {
  public:
    /**
     * @brief Creates the window and its event loop.
     * @param config Creation parameters.
     * @throws std::runtime_error If the size is not positive or the window
     * cannot be created.
     */
    explicit Window(const WindowConfig& config);
    /** @brief Destroys the window and its event loop. */
    ~Window();

    Window(const Window&) = delete;
    Window& operator=(const Window&) = delete;

    /** @brief Returns the token the Rust window crate knows the window by; the
     * renderer is given the same token. */
    [[nodiscard]] std::uint64_t token() const noexcept;
    /** @brief Returns the native window handle, or zero. */
    [[nodiscard]] std::uint64_t native_handle() const noexcept;
    /**
     * @brief Takes the next pending event, pumping the event loop without
     * blocking when none is queued.
     * @param event Receives the event.
     * @return False when there is none.
     */
    [[nodiscard]] bool poll_event(WindowEvent& event);
    /**
     * @brief Takes the next event, waiting for one when none is queued.
     * @param event Receives the event.
     * @param timeout_ms Longest wait in milliseconds.
     * @return False on timeout.
     */
    [[nodiscard]] bool wait_event(WindowEvent& event, int timeout_ms);
    /** @brief Applies relative mode and grab for a mouse mode; true if the
     * grab was applied. */
    bool set_mouse_mode(MouseMode mode) const noexcept;
    /** @brief Starts or stops text input events. */
    void set_text_input(bool enabled) const noexcept;
    /** @brief Places the input method's candidate window, in logical pixels. */
    void set_text_input_area(Vec2 position, Vec2 size) const noexcept;
    /** @brief Reads the sizes and state of the window; false on failure. */
    [[nodiscard]] bool metrics(WindowMetrics& out) const noexcept;
    /** @brief Gets the window size in screen coordinates; false on failure. */
    [[nodiscard]] bool size(int& width, int& height) const noexcept;
    /** @brief Gets the window size in pixels; false on failure. */
    [[nodiscard]] bool drawable_size(int& width, int& height) const noexcept;

  private:
    std::uint64_t token_{};
    std::vector<std::uint8_t> payload_;

    /** @brief Pops one queued event without pumping. */
    [[nodiscard]] bool take(WindowEvent& event);
};

} // namespace voxel
