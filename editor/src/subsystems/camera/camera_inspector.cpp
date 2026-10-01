#include "subsystems/camera/camera_inspector.hpp"

#include "app/authoring.hpp"
#include "app/editor_context.hpp"
#include "app/subsystem.hpp"
#include "app/theme.hpp"
#include "panels/property_table.hpp"
#include "viewport/gizmo_draw.hpp"

#include <array>
#include <cmath>
#include <memory>

namespace voxel::editor {
namespace {

constexpr float gizmo_depth = 1.5F;

/** Viewport gizmo drawing a camera's frustum outline at a fixed depth. */
class CameraGizmo final : public GizmoContribution {
  public:
    /** @brief Returns the camera component key. */
    [[nodiscard]] std::string_view component_type() const noexcept override {
        return component_keys::camera;
    }

    /**
     * @brief Draws the camera marker, a frustum rectangle sized by field of
     * view or orthographic size, and labels the current camera.
     * @param draw Gizmo drawing helper.
     * @param context Editor state.
     * @param entity Entity owning the component.
     * @param component Component drawn.
     * @param selected Whether the entity is selected.
     */
    void draw(const GizmoDraw& draw, EditorContext& context, Guid entity,
              const ComponentRecord& component, bool selected) const override {
        const Document* document = context.document();
        if (document == nullptr) {
            return;
        }
        const Transform global =
            node_global_transform(document->content(), entity);
        const ImU32 color = ImGui::ColorConvertFloat4ToU32(
            ImVec4{0.55F, 0.78F, 1.0F, selected ? 1.0F : 0.55F});
        const GizmoStroke stroke{color, selected ? 1.5F : 1.0F};

        draw.marker(global.origin, selected ? 7.0F : 5.0F, stroke);

        float half_height = property_float(component, "size", 1.0F) * 0.5F;
        if (property_string(component, "projection", "perspective") ==
            "perspective") {
            const float half_fov =
                radians(property_float(component, "fov_degrees", 75.0F) * 0.5F);
            half_height = std::tan(half_fov) * gizmo_depth;
        }
        const float half_width = half_height;

        const Vec3 forward = -global.basis.z * gizmo_depth;
        const Vec3 right = global.basis.x * half_width;
        const Vec3 up = global.basis.y * half_height;
        const Vec3 center = global.origin + forward;
        const std::array<Vec3, 4> corners{
            center - right - up, center + right - up, center + right + up,
            center - right + up};

        for (std::size_t index = 0; index < corners.size(); ++index) {
            const Vec3& from = corners[index];
            const Vec3& to = corners[(index + 1) % corners.size()];
            draw.line(GizmoSegment{from, to}, stroke);
            draw.line(GizmoSegment{global.origin, from}, stroke);
        }

        draw.line(GizmoSegment{corners[3], corners[3] + (up * 0.35F)}, stroke);
        draw.line(GizmoSegment{corners[2], corners[2] + (up * 0.35F)}, stroke);

        if (property_bool(component, "current", false)) {
            draw.label(global.origin, color, "current");
        }
    }
};

} // namespace

void register_camera_subsystem(SubsystemRegistry& registry) {
    registry.add_gizmo(std::make_unique<CameraGizmo>());
}

} // namespace voxel::editor
