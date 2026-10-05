#pragma once

#include "platform/window/window.hpp"

#include <voxel/ui_control.hpp>

namespace voxel {

/**
 * @brief Converts a window event into a UI event.
 * @param event The window event.
 * @param out Receives the UI event when translated.
 * @return True if the event maps to a UI event.
 */
[[nodiscard]] bool translate_ui_event(const WindowEvent& event, ui::Event& out);

} // namespace voxel
