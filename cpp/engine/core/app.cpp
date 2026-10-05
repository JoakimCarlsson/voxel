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

bool App::plays_particles() const {
    return true;
}

bool App::wants_exit() const {
    return false;
}

bool App::simulates_physics() const {
    return true;
}

} // namespace voxel
