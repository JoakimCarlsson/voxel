#include "subsystems/camera/camera_inspector.hpp"

#include "app/editor_context.hpp"
#include "app/subsystem.hpp"
#include "app/theme.hpp"
#include "document/prefab_edit.hpp"
#include "panels/property_table.hpp"
#include "viewport/gizmo_draw.hpp"

#include <array>
#include <cmath>
#include <memory>

namespace voxel::editor {
namespace {

constexpr std::array<const char*, 2> projection_modes{"Perspective",
                                                      "Orthographic"};
constexpr std::array<const char*, 2> keep_aspects{"Width", "Height"};

// How far down -Z the frustum outline is drawn, so a camera stays readable
// without stretching to its far plane.
constexpr float gizmo_depth = 1.5F;

class CameraInspector final : public InspectorContribution {
  public:
    [[nodiscard]] std::string_view title() const noexcept override {
        return "Camera";
    }

    [[nodiscard]] bool
    can_handle(const PrefabNode& node) const noexcept override {
        return node.kind == PrefabNodeKind::Camera;
    }

    void inspect(EditorContext& context, std::int32_t node) override {
        NodeEdit edit{context, node};
        if (!begin_property_table("camera")) {
            return;
        }
        PrefabCamera& camera = edit.value().camera;

        int mode = static_cast<int>(camera.mode);
        if (property_combo("Projection", mode, projection_modes)) {
            camera.mode = static_cast<ProjectionMode>(mode);
        }
        edit.track("Projection mode");

        if (camera.mode == ProjectionMode::Perspective) {
            static_cast<void>(property_float("Field of view",
                                             camera.fov_degrees, 0.25F, 1.0F,
                                             179.0F));
            edit.track("Field of view");
        } else {
            static_cast<void>(
                property_float("Size", camera.size, 0.05F, 0.01F, 1000.0F));
            edit.track("Camera size");
        }

        static_cast<void>(
            property_float("Near", camera.z_near, 0.01F, 0.001F, 100.0F));
        edit.track("Near plane");

        static_cast<void>(
            property_float("Far", camera.z_far, 1.0F, 0.01F, 100000.0F));
        edit.track("Far plane");

        int keep = static_cast<int>(camera.keep_aspect);
        if (property_combo("Keep aspect", keep, keep_aspects)) {
            camera.keep_aspect = static_cast<KeepAspect>(keep);
        }
        edit.track("Keep aspect");

        static_cast<void>(property_float("H offset", camera.h_offset, 0.01F,
                                         -100.0F, 100.0F));
        edit.track("Horizontal offset");

        static_cast<void>(property_float("V offset", camera.v_offset, 0.01F,
                                         -100.0F, 100.0F));
        edit.track("Vertical offset");

        static_cast<void>(property_checkbox("Current", camera.current));
        edit.track("Current camera", DocumentChange::Structure);
        end_property_table();
    }
};

class CameraGizmo final : public GizmoContribution {
  public:
    [[nodiscard]] bool
    can_handle(const PrefabNode& node) const noexcept override {
        return node.kind == PrefabNodeKind::Camera;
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
        const PrefabCamera& camera = source.camera;
        const ImU32 color = ImGui::ColorConvertFloat4ToU32(
            ImVec4{0.55F, 0.78F, 1.0F, selected ? 1.0F : 0.55F});
        const GizmoStroke stroke{color, selected ? 1.5F : 1.0F};

        draw.marker(global.origin, selected ? 7.0F : 5.0F, stroke);

        // Half-extents of the outline at gizmo_depth, in camera-local units.
        float half_height = camera.size * 0.5F;
        if (camera.mode == ProjectionMode::Perspective) {
            const float half_fov =
                camera.fov_degrees * 0.5F * 3.14159265F / 180.0F;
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

        // A short stub on +Y marks which way is up through the lens.
        draw.line(GizmoSegment{corners[3], corners[3] + (up * 0.35F)}, stroke);
        draw.line(GizmoSegment{corners[2], corners[2] + (up * 0.35F)}, stroke);

        if (camera.current) {
            draw.label(global.origin, color, "current");
        }
    }
};

} // namespace

void register_camera_subsystem(SubsystemRegistry& registry) {
    registry.add_inspector(std::make_unique<CameraInspector>());
    registry.add_gizmo(std::make_unique<CameraGizmo>());
}

} // namespace voxel::editor
