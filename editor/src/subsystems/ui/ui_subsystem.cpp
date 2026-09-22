#include "subsystems/ui/ui_subsystem.hpp"

#include "app/subsystem.hpp"
#include "subsystems/ui/ui_canvas.hpp"
#include "subsystems/ui/ui_preview.hpp"

namespace voxel::editor {

void register_ui_subsystem(SubsystemRegistry& registry) {
    registry.add_frame(make_ui_preview());
    registry.add_overlay(make_ui_canvas());
}

} // namespace voxel::editor
