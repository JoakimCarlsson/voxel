#pragma once

struct SDL_Window;

namespace voxel {

void bind_desktop_window(SDL_Window* window) noexcept;
void pump_file_dialogs();
void release_desktop_resources() noexcept;

} // namespace voxel
