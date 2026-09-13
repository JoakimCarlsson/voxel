#include "subsystems/light/light_inspector.hpp"

#include "app/editor_context.hpp"
#include "app/subsystem.hpp"
#include "app/theme.hpp"
#include "document/prefab_edit.hpp"
#include "panels/property_table.hpp"
#include "viewport/gizmo_draw.hpp"

#include <array>
#include <memory>

namespace voxel::editor {
namespace {

constexpr std::array<const char*, 3> light_kinds{"Directional", "Point",
                                                 "Spot"};

class LightInspector final : public InspectorContribution {
  public:
    [[nodiscard]] std::string_view title() const noexcept override {
        return "Light";
    }

    [[nodiscard]] bool
    can_handle(const PrefabNode& node) const noexcept override {
        return node.kind == PrefabNodeKind::Light;
    }

    void inspect(EditorContext& context, std::int32_t node) override {
        NodeEdit edit{context, node};
        if (!begin_property_table("light")) {
            return;
        }
        PrefabLight& light = edit.value().light;

        int kind = static_cast<int>(light.kind);
        if (property_combo("Kind", kind, light_kinds)) {
            light.kind = static_cast<PrefabLightKind>(kind);
        }
        edit.track("Light kind", DocumentChange::Structure);

        static_cast<void>(property_color("Color", light.color));
        edit.track("Light colour");

        static_cast<void>(
            property_float("Energy", light.energy, 0.05F, 0.0F, 1000.0F));
        edit.track("Light energy");

        if (light.kind != PrefabLightKind::Directional) {
            static_cast<void>(
                property_float("Range", light.range, 0.05F, 0.01F, 500.0F));
            edit.track("Light range");
            static_cast<void>(
                property_float("Size", light.size, 0.01F, 0.0F, 10.0F));
            edit.track("Light size");
        }
        if (light.kind == PrefabLightKind::Spot) {
            static_cast<void>(property_float("Angle", light.spot_angle_degrees,
                                             0.25F, 1.0F, 89.0F));
            edit.track("Spot angle");
            static_cast<void>(property_float("Blend", light.spot_angle_blend,
                                             0.005F, 0.0F, 1.0F));
            edit.track("Spot blend");
        }
        if (light.kind == PrefabLightKind::Directional) {
            static_cast<void>(property_float("Angular size", light.angular_size,
                                             0.01F, 0.0F, 30.0F));
            edit.track("Angular size");
        }

        static_cast<void>(property_checkbox("Shadow", light.shadow));
        edit.track("Light shadow");
        end_property_table();
    }
};

class LightGizmo final : public GizmoContribution {
  public:
    [[nodiscard]] bool
    can_handle(const PrefabNode& node) const noexcept override {
        return node.kind == PrefabNodeKind::Light;
    }

    void draw(const GizmoDraw& draw, EditorContext& context, std::int32_t node,
              bool selected) const override {
        const Document* document = context.document();
        if (document == nullptr) {
            return;
        }
        const PrefabNode& source =
            document->prefab().nodes()[static_cast<std::size_t>(node)];
        const Transform global = global_transform(document->prefab(), node);
        const PrefabLight& light = source.light;
        const ImU32 color = ImGui::ColorConvertFloat4ToU32(
            ImVec4{light.color.r, light.color.g, light.color.b,
                   selected ? 1.0F : 0.55F});
        const Vec3 direction = -global.basis.z;

        const GizmoStroke stroke{color, 1.0F};
        draw.marker(global.origin, selected ? 7.0F : 5.0F, stroke);
        switch (light.kind) {
        case PrefabLightKind::Directional:
            draw.line(
                GizmoSegment{global.origin, global.origin + (direction * 1.0F)},
                GizmoStroke{color, 1.5F});
            break;
        case PrefabLightKind::Point:
            draw.circle(GizmoCircle{global.origin, world_up, light.range},
                        stroke);
            draw.circle(
                GizmoCircle{global.origin, Vec3{1.0F, 0.0F, 0.0F}, light.range},
                stroke);
            break;
        case PrefabLightKind::Spot:
            draw.cone(GizmoCone{global.origin, direction,
                                light.spot_angle_degrees * 0.5F, light.range},
                      color);
            break;
        }
    }
};

} // namespace

void register_light_subsystem(SubsystemRegistry& registry) {
    registry.add_inspector(std::make_unique<LightInspector>());
    registry.add_gizmo(std::make_unique<LightGizmo>());
}

} // namespace voxel::editor
