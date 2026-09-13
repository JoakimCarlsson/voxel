#include "app/subsystem.hpp"

#include "panels/property_table.hpp"
#include "subsystems/camera/camera_inspector.hpp"
#include "subsystems/light/light_inspector.hpp"
#include "subsystems/voxel/voxel_inspector.hpp"

#include <imgui.h>
#include <string>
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

void SubsystemRegistry::inspect(EditorContext& context, std::int32_t node,
                                const PrefabNode& source) {
    for (const std::unique_ptr<InspectorContribution>& contribution :
         inspectors_) {
        if (!contribution->can_handle(source)) {
            continue;
        }
        const std::string title{contribution->title()};
        if (ImGui::CollapsingHeader(title.c_str(),
                                    ImGuiTreeNodeFlags_DefaultOpen)) {
            contribution->inspect(context, node);
        }
    }
}

void SubsystemRegistry::draw_gizmos(const GizmoDraw& draw,
                                    EditorContext& context, std::int32_t node,
                                    const PrefabNode& source,
                                    bool selected) const {
    for (const std::unique_ptr<GizmoContribution>& contribution : gizmos_) {
        if (contribution->can_handle(source)) {
            contribution->draw(draw, context, node, selected);
        }
    }
}

void register_builtin_subsystems(SubsystemRegistry& registry) {
    register_camera_subsystem(registry);
    register_light_subsystem(registry);
    register_voxel_subsystem(registry);
}

} // namespace voxel::editor
