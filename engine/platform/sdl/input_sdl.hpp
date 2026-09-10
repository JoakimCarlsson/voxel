#pragma once

#include <SDL3/SDL_events.h>
#include <voxel/input.hpp>

namespace voxel {

class InputAccess {
  public:
    static void begin_frame(Input& input);
    static void begin_step(Input& input) noexcept;
    static void end_step(Input& input) noexcept;
    static void set_viewport_size(Input& input, Vec2 size) noexcept;
    static void process_event(Input& input, const SDL_Event& event,
                              bool capture_mouse = false,
                              bool capture_keyboard = false);
};

} // namespace voxel
