#pragma once

#include "platform/window/window.hpp"

#include <voxel/input.hpp>

namespace voxel {

/** @brief Maps a physical key to an engine key; Key::unknown if the engine does
 * not track it. */
[[nodiscard]] Key key_from_physical(PhysicalKey key);

/** Privileged access to Input state for the platform layer. */
class InputAccess {
  public:
    /** @brief Starts a frame: clears per-frame edges and deltas. */
    static void begin_frame(Input& input);
    /** @brief Starts a fixed step. */
    static void begin_step(Input& input) noexcept;
    /** @brief Ends a fixed step. */
    static void end_step(Input& input) noexcept;
    /** @brief Sets the size of the viewport that mouse positions are relative
     * to. */
    static void set_viewport_size(Input& input, Vec2 size) noexcept;
    /**
     * @brief Applies one window event to the input state.
     * @param capture_mouse Release held mouse buttons instead of applying mouse
     * events.
     * @param capture_keyboard Release held keys instead of applying keyboard
     * events.
     */
    static void process_event(Input& input, const WindowEvent& event,
                              bool capture_mouse = false,
                              bool capture_keyboard = false);
};

} // namespace voxel
