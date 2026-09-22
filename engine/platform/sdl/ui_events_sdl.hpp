#pragma once

#include <SDL3/SDL_events.h>
#include <voxel/ui_control.hpp>

namespace voxel {

[[nodiscard]] bool translate_ui_event(const SDL_Event& event, ui::Event& out);

} // namespace voxel
