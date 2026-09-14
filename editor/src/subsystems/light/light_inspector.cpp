#include "subsystems/light/light_inspector.hpp"

#include "app/editor_context.hpp"
#include "app/subsystem.hpp"
#include "app/theme.hpp"
#include "document/document_edit.hpp"
#include "panels/property_table.hpp"
#include "viewport/gizmo_draw.hpp"

#include <memory>
#include <string>

namespace voxel::editor {
namespace {

class LightGizmo final : public GizmoContribution {
  public:
    explicit LightGizmo(std::string_view type) : type_{type} {}

    [[nodiscard]] std::string_view component_type() const noexcept override {
        return type_;
    }

    void draw(const GizmoDraw& draw, EditorContext& context, Guid entity,
              const ComponentRecord& component, bool selected) const override {
        const Document* document = context.document();
        if (document == nullptr) {
            return;
        }
        const Transform global =
            node_global_transform(document->content(), entity);
        const Color tint = property_color(component, "color", Color{});
        const ImU32 color = ImGui::ColorConvertFloat4ToU32(
            ImVec4{tint.r, tint.g, tint.b, selected ? 1.0F : 0.55F});
        const Vec3 direction = -global.basis.z;
        const GizmoStroke stroke{color, 1.0F};
        draw.marker(global.origin, selected ? 7.0F : 5.0F, stroke);

        if (type_ == component_keys::directional_light) {
            draw.line(
                GizmoSegment{global.origin, global.origin + (direction * 1.0F)},
                GizmoStroke{color, 1.5F});
            return;
        }
        const float range = property_float(component, "range", 5.0F);
        if (type_ == component_keys::spot_light) {
            draw.cone(
                GizmoCone{global.origin, direction,
                          property_float(component, "angle_degrees", 45.0F) *
                              0.5F,
                          range},
                color);
            return;
        }
        draw.circle(GizmoCircle{global.origin, world_up, range}, stroke);
        draw.circle(GizmoCircle{global.origin, Vec3{1.0F, 0.0F, 0.0F}, range},
                    stroke);
    }

  private:
    std::string_view type_;
};

} // namespace

void register_light_subsystem(SubsystemRegistry& registry) {
    registry.add_gizmo(
        std::make_unique<LightGizmo>(component_keys::directional_light));
    registry.add_gizmo(
        std::make_unique<LightGizmo>(component_keys::point_light));
    registry.add_gizmo(
        std::make_unique<LightGizmo>(component_keys::spot_light));
}

} // namespace voxel::editor
