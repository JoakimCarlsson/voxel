#include "app/subsystem.hpp"

#include "subsystems/camera/camera_inspector.hpp"
#include "subsystems/light/light_inspector.hpp"
#include "subsystems/voxel/voxel_inspector.hpp"

#include <utility>

namespace voxel::editor {

void SubsystemRegistry::add_inspector(
    std::unique_ptr<InspectorContribution> contribution) {
    if (contribution != nullptr) {
        inspectors_.push_back(std::move(contribution));
    }
}

void SubsystemRegistry::add_gizmo(
    std::unique_ptr<GizmoContribution> contribution) {
    if (contribution != nullptr) {
        gizmos_.push_back(std::move(contribution));
    }
}

InspectorContribution*
SubsystemRegistry::inspector(std::string_view type) const noexcept {
    for (const std::unique_ptr<InspectorContribution>& contribution :
         inspectors_) {
        if (contribution->component_type() == type) {
            return contribution.get();
        }
    }
    return nullptr;
}

void SubsystemRegistry::draw_gizmos(const GizmoDraw& draw,
                                    EditorContext& context, Guid entity,
                                    const ComponentRecord& component,
                                    bool selected) const {
    for (const std::unique_ptr<GizmoContribution>& contribution : gizmos_) {
        if (contribution->component_type() == component.type) {
            contribution->draw(draw, context, entity, component, selected);
        }
    }
}

void register_builtin_subsystems(SubsystemRegistry& registry) {
    register_camera_subsystem(registry);
    register_light_subsystem(registry);
    register_voxel_subsystem(registry);
}

} // namespace voxel::editor
