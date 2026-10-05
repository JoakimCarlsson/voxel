#pragma once

#include "platform/window/window.hpp"

namespace voxel {

/**
 * @brief Records the window that dialogs and desktop integration use.
 * @param window The window, or null to forget it.
 */
void bind_desktop_window(const Window* window) noexcept;
/** @brief Delivers completed file dialog results on the calling thread. */
void pump_file_dialogs();
/** @brief Releases the desktop state held by this module. */
void release_desktop_resources() noexcept;

} // namespace voxel
