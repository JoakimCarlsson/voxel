#pragma once

#include <SDL3/SDL_events.h>
#include <SDL3/SDL_scancode.h>
#include <cstdint>
#include <voxel/input.hpp>

namespace voxel {

/** @brief Maps an SDL scancode to an engine key. */
[[nodiscard]] Key key_from_sdl(SDL_Scancode code);
/** @brief Maps an SDL mouse button index to an engine mouse button. */
[[nodiscard]] MouseButton mouse_button_from_sdl(std::uint8_t button);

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
     * @brief Applies one SDL event to the input state.
     * @param capture_mouse Release held mouse buttons instead of applying mouse
     * events.
     * @param capture_keyboard Release held keys instead of applying keyboard
     * events.
     */
    static void process_event(Input& input, const SDL_Event& event,
                              bool capture_mouse = false,
                              bool capture_keyboard = false);
};

} // namespace voxel
