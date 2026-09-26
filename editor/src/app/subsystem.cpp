#include "app/subsystem.hpp"

#include "subsystems/animation/animation_inspector.hpp"
#include "subsystems/audio/audio_inspector.hpp"
#include "subsystems/camera/camera_inspector.hpp"
#include "subsystems/light/light_inspector.hpp"
#include "subsystems/particles/particles_subsystem.hpp"
#include "subsystems/ui/ui_subsystem.hpp"
#include "subsystems/voxel/voxel_inspector.hpp"

#include <algorithm>
#include <utility>

namespace voxel::editor {

void FrameContribution::project_changed() {}

void FrameContribution::document_closed() {}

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

void SubsystemRegistry::add_panel(
    std::unique_ptr<PanelContribution> contribution) {
    if (contribution != nullptr) {
        panels_.push_back(std::move(contribution));
    }
}

void SubsystemRegistry::add_frame(
    std::unique_ptr<FrameContribution> contribution) {
    if (contribution != nullptr) {
        frames_.push_back(std::move(contribution));
    }
}

void SubsystemRegistry::add_overlay(
    std::unique_ptr<OverlayContribution> contribution) {
    if (contribution != nullptr) {
        overlays_.push_back(std::move(contribution));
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

bool SubsystemRegistry::has_gizmo(std::string_view type) const noexcept {
    return std::ranges::any_of(
        gizmos_, [type](const std::unique_ptr<GizmoContribution>& gizmo) {
            return gizmo->component_type() == type;
        });
}

std::span<const std::unique_ptr<PanelContribution>>
SubsystemRegistry::panels() const noexcept {
    return panels_;
}

void SubsystemRegistry::update_frame(EditorContext& context,
                                     const FrameInfo& frame) const {
    for (const std::unique_ptr<FrameContribution>& contribution : frames_) {
        contribution->update(context, frame);
    }
}

bool SubsystemRegistry::update_overlays(EditorContext& context,
                                        const OverlayInput& input) const {
    bool used = false;
    for (const std::unique_ptr<OverlayContribution>& contribution : overlays_) {
        used = contribution->update(context, input) || used;
    }
    return used;
}

void SubsystemRegistry::project_changed() const {
    for (const std::unique_ptr<FrameContribution>& contribution : frames_) {
        contribution->project_changed();
    }
}

void SubsystemRegistry::document_closed() const {
    for (const std::unique_ptr<FrameContribution>& contribution : frames_) {
        contribution->document_closed();
    }
}

void register_builtin_subsystems(SubsystemRegistry& registry) {
    register_camera_subsystem(registry);
    register_light_subsystem(registry);
    register_voxel_subsystem(registry);
    register_audio_subsystem(registry);
    register_animation_subsystem(registry);
    register_particles_subsystem(registry);
    register_ui_subsystem(registry);
}

} // namespace voxel::editor
