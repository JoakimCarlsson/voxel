#include "app/editor_context.hpp"
#include "app/subsystem.hpp"
#include "app/theme.hpp"
#include "document/prefab_edit.hpp"
#include "panels/panels.hpp"
#include "panels/property_table.hpp"

#include <cstddef>
#include <imgui.h>
#include <string>

namespace voxel::editor {
namespace {

void draw_identity(EditorContext& context, std::int32_t node) {
    NodeEdit edit{context, node};
    if (!begin_property_table("identity")) {
        return;
    }
    if (property_text("Name", edit.value().name)) {
        edit.value().name =
            unique_node_name(context.document()->prefab(), edit.value().name);
    }
    edit.track("Rename", DocumentChange::Node);
    property_readonly("Kind", [&edit]() -> std::string_view {
        switch (edit.value().kind) {
        case PrefabNodeKind::Group:
            return "Group";
        case PrefabNodeKind::Vox:
            return "Vox";
        case PrefabNodeKind::Light:
            return "Light";
        case PrefabNodeKind::Location:
            return "Location";
        case PrefabNodeKind::Camera:
            return "Camera";
        case PrefabNodeKind::Instance:
            break;
        }
        return "Instance";
    }());
    end_property_table();
}

void draw_transform(EditorContext& context, std::int32_t node) {
    if (!ImGui::CollapsingHeader("Transform", ImGuiTreeNodeFlags_DefaultOpen)) {
        return;
    }
    NodeEdit edit{context, node};
    if (!begin_property_table("transform")) {
        return;
    }
    static_cast<void>(
        property_vector("Position", edit.value().transform.origin, 0.01F));
    edit.track("Move");

    Vec3 euler = euler_degrees_from_basis(edit.value().transform.basis);
    if (property_rotation("Rotation", euler)) {
        edit.value().transform.basis = basis_from_euler_degrees(euler);
    }
    edit.track("Rotate");
    end_property_table();
}

} // namespace

void draw_inspector_panel(EditorContext& context) {
    Document* document = context.document();
    if (document == nullptr) {
        ImGui::TextDisabled("No scene open");
        return;
    }
    const std::int32_t node = document->selection().primary();
    if (!is_valid_node(document->prefab(), node)) {
        ImGui::TextDisabled("Nothing selected");
        return;
    }

    draw_identity(context, node);
    draw_transform(context, node);
    context.subsystems.inspect(
        context, node,
        document->prefab().nodes()[static_cast<std::size_t>(node)]);
}

} // namespace voxel::editor
