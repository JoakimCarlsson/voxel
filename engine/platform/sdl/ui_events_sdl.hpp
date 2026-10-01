#pragma once

#include <SDL3/SDL_events.h>
#include <voxel/ui_control.hpp>

namespace voxel {

/**
 * @brief Converts an SDL event into a UI event.
 * @param event The SDL event.
 * @param out Receives the UI event when translated.
 * @return True if the event maps to a UI event.
 */
[[nodiscard]] bool translate_ui_event(const SDL_Event& event, ui::Event& out);

} // namespace voxel
