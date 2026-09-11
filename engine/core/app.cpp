#include <voxel/app.hpp>

namespace voxel {

void App::configure_input(InputMap&) {}

void App::fixed_update(Scene&, const FixedFrameInfo&) {}

bool App::has_debug_ui() const {
    return false;
}

void App::debug_ui(Scene&) {}

} // namespace voxel
