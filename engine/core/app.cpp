#include <voxel/app.hpp>

namespace voxel {

void App::configure_input(InputMap&) {}

void App::configure_ui() {}

void App::fixed_update(const AppContext&, const FixedFrameInfo&) {}

void App::file_dropped(const FileDrop&) {}

bool App::plays_audio() const {
    return true;
}

bool App::plays_animation() const {
    return true;
}

bool App::simulates_physics() const {
    return true;
}

bool App::has_engine_hud() const {
    return true;
}

bool App::has_engine_debug_panel() const {
    return true;
}

bool App::has_debug_ui() const {
    return false;
}

void App::debug_ui(Scene&) {}

} // namespace voxel
