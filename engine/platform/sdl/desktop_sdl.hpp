#pragma once

struct SDL_Window;

namespace voxel {

/** @brief Records the window that native dialogs and desktop integration use.
 */
void bind_desktop_window(SDL_Window* window) noexcept;
/** @brief Delivers completed file dialog results on the calling thread. */
void pump_file_dialogs();
/** @brief Releases native desktop resources acquired by this module. */
void release_desktop_resources() noexcept;

} // namespace voxel
