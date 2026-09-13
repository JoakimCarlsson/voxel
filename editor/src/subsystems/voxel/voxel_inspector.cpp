#include "subsystems/voxel/voxel_inspector.hpp"

#include "app/asset_watch.hpp"
#include "app/editor_context.hpp"
#include "app/subsystem.hpp"
#include "app/theme.hpp"
#include "document/prefab_edit.hpp"
#include "panels/property_table.hpp"
#include "preview/preview.hpp"
#include "viewport/gizmo_draw.hpp"

#include <array>
#include <exception>
#include <memory>
#include <string>
#include <voxel/vox_model.hpp>

namespace voxel::editor {
namespace {

constexpr std::array<const char*, 3> body_kinds{"None", "Static", "Dynamic"};
constexpr const char* asset_payload = "voxel.editor.asset";

class VoxInspector final : public InspectorContribution {
  public:
    [[nodiscard]] std::string_view title() const noexcept override {
        return "Vox";
    }

    [[nodiscard]] bool
    can_handle(const PrefabNode& node) const noexcept override {
        return node.kind == PrefabNodeKind::Vox;
    }

    void inspect(EditorContext& context, std::int32_t node) override {
        NodeEdit edit{context, node};
        if (!begin_property_table("vox")) {
            return;
        }
        PrefabVox& vox = edit.value().vox;

        static_cast<void>(property_path("File", vox.file, "model.vox"));
        edit.track("Vox file", DocumentChange::Structure);
        if (ImGui::BeginDragDropTarget()) {
            const ImGuiPayload* payload =
                ImGui::AcceptDragDropPayload(asset_payload);
            if (payload != nullptr && payload->Data != nullptr) {
                vox.file = static_cast<const char*>(payload->Data);
                edit.commit("Vox file");
            }
            ImGui::EndDragDropTarget();
        }

        static_cast<void>(property_path("Object", vox.object, "first"));
        edit.track("Vox object", DocumentChange::Structure);

        int body = static_cast<int>(vox.body);
        if (property_combo("Body", body, body_kinds)) {
            vox.body = static_cast<PrefabBodyKind>(body);
        }
        edit.track("Vox body", DocumentChange::Structure);

        if (vox.body != PrefabBodyKind::None) {
            int anchor = vox.anchor_below;
            property_label("Anchor below");
            ImGui::PushID("anchor");
            if (ImGui::DragInt("##value", &anchor, 1.0F, -1, 255)) {
                vox.anchor_below = anchor;
            }
            ImGui::PopID();
            edit.track("Vox anchor", DocumentChange::Structure);
        }

        const Aabb bounds = node_local_bounds(context.assets, edit.value());
        const Vec3 extent = bounds.max - bounds.min;
        property_readonly("Size", std::to_string(extent.x) + " x " +
                                      std::to_string(extent.y) + " x " +
                                      std::to_string(extent.z) + " m");
        end_property_table();
    }
};

class VoxGizmo final : public GizmoContribution {
  public:
    [[nodiscard]] bool
    can_handle(const PrefabNode& node) const noexcept override {
        return node.kind == PrefabNodeKind::Vox &&
               node.vox.body != PrefabBodyKind::None;
    }

    void draw(const GizmoDraw& draw, EditorContext& context, std::int32_t node,
              bool selected) const override {
        const Document* document = context.document();
        if (document == nullptr || !selected) {
            return;
        }
        const PrefabNode& source =
            document->prefab().nodes()[static_cast<std::size_t>(node)];
        const Aabb local = node_local_bounds(context.assets, source);
        const Transform global = global_transform(document->prefab(), node);
        const ImU32 color = source.vox.body == PrefabBodyKind::Dynamic
                                ? palette().axis_y
                                : palette().text_secondary;
        draw.box(global, local, GizmoStroke{color, 1.0F});
        if (source.vox.anchor_below >= 0) {
            const float height = static_cast<float>(source.vox.anchor_below) *
                                 VoxelGrid::voxel_size_meters;
            const Aabb slab{Vec3{local.min.x, local.min.y, local.min.z},
                            Vec3{local.max.x, height, local.max.z}};
            draw.box(global, slab, GizmoStroke{palette().warning, 1.0F});
        }
    }
};

} // namespace

void register_voxel_subsystem(SubsystemRegistry& registry) {
    registry.add_inspector(std::make_unique<VoxInspector>());
    registry.add_gizmo(std::make_unique<VoxGizmo>());
}

} // namespace voxel::editor
