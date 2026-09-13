#include "app/editor_context.hpp"
#include "app/theme.hpp"
#include "document/prefab_edit.hpp"
#include "panels/panels.hpp"
#include "panels/search.hpp"

#include <cstddef>
#include <imgui.h>
#include <memory>
#include <string>
#include <vector>

namespace voxel::editor {
namespace {

constexpr const char* drag_payload = "voxel.editor.node";
constexpr std::size_t filter_capacity = 128;

[[nodiscard]] const char* node_kind_name(PrefabNodeKind kind) noexcept {
    switch (kind) {
    case PrefabNodeKind::Group:
        return "group";
    case PrefabNodeKind::Vox:
        return "vox";
    case PrefabNodeKind::Light:
        return "light";
    case PrefabNodeKind::Location:
        return "location";
    case PrefabNodeKind::Instance:
        break;
    }
    return "instance";
}

void draw_node(EditorContext& context, Document& document, std::int32_t node,
               std::string_view filter);

void draw_children(EditorContext& context, Document& document,
                   std::int32_t parent, std::string_view filter) {
    for (const std::int32_t child : child_nodes(document.prefab(), parent)) {
        draw_node(context, document, child, filter);
    }
}

void draw_node(EditorContext& context, Document& document, std::int32_t node,
               std::string_view filter) {
    const PrefabNode& source =
        document.prefab().nodes()[static_cast<std::size_t>(node)];
    const std::vector<std::int32_t> children =
        child_nodes(document.prefab(), node);

    if (!filter.empty() && !matches_query(filter, source.name) &&
        children.empty()) {
        return;
    }

    ImGuiTreeNodeFlags flags = ImGuiTreeNodeFlags_OpenOnArrow |
                               ImGuiTreeNodeFlags_SpanAvailWidth |
                               ImGuiTreeNodeFlags_DefaultOpen;
    if (children.empty()) {
        flags |= ImGuiTreeNodeFlags_Leaf;
    }
    if (document.selection().contains(node)) {
        flags |= ImGuiTreeNodeFlags_Selected;
    }

    ImGui::PushID(node);
    const std::string label =
        source.name.empty() ? std::string{"Node"} : source.name;
    const bool open = ImGui::TreeNodeEx("##node", flags, "%s", label.c_str());

    if (ImGui::IsItemClicked() && !ImGui::IsItemToggledOpen()) {
        if (ImGui::GetIO().KeyCtrl) {
            document.selection().toggle(node);
        } else {
            document.selection().set(node);
        }
    }

    if (ImGui::BeginDragDropSource(ImGuiDragDropFlags_None)) {
        ImGui::SetDragDropPayload(drag_payload, &node, sizeof(node));
        ImGui::TextUnformatted(label.c_str());
        ImGui::EndDragDropSource();
    }
    if (ImGui::BeginDragDropTarget()) {
        const ImGuiPayload* payload =
            ImGui::AcceptDragDropPayload(drag_payload);
        if (payload != nullptr &&
            payload->DataSize == static_cast<int>(sizeof(std::int32_t))) {
            std::int32_t moved = -1;
            std::memcpy(&moved, payload->Data, sizeof(moved));
            if (moved != node && !is_ancestor(document.prefab(), moved, node)) {
                document.apply(std::make_unique<ReparentNodeCommand>(
                    moved, node, "Reparent"));
            }
        }
        ImGui::EndDragDropTarget();
    }

    ImGui::SameLine();
    ImGui::PushStyleColor(ImGuiCol_Text, to_vec4(palette().text_disabled));
    ImGui::TextUnformatted(node_kind_name(source.kind));
    ImGui::PopStyleColor();

    if (ImGui::BeginPopupContextItem("node_menu")) {
        document.selection().set(node);
        if (ImGui::MenuItem(
                action_label(EditorAction::DuplicateSelection),
                action_shortcut(EditorAction::DuplicateSelection))) {
            context.actions.request(EditorAction::DuplicateSelection);
        }
        if (ImGui::MenuItem(action_label(EditorAction::DeleteSelection),
                            action_shortcut(EditorAction::DeleteSelection))) {
            context.actions.request(EditorAction::DeleteSelection);
        }
        ImGui::Separator();
        if (ImGui::MenuItem(action_label(EditorAction::FocusSelection),
                            action_shortcut(EditorAction::FocusSelection))) {
            context.actions.request(EditorAction::FocusSelection);
        }
        ImGui::EndPopup();
    }

    if (open) {
        draw_children(context, document, node, filter);
        ImGui::TreePop();
    }
    ImGui::PopID();
}

} // namespace

void draw_hierarchy_panel(EditorContext& context) {
    Document* document = context.document();
    if (document == nullptr) {
        ImGui::TextDisabled("No scene open");
        return;
    }

    static std::array<char, filter_capacity> filter{};
    ImGui::SetNextItemWidth(-FLT_MIN);
    ImGui::InputTextWithHint("##filter", "Filter", filter.data(),
                             filter.size());
    const std::string_view query{filter.data()};

    if (ImGui::BeginChild("tree", ImVec2{0.0F, 0.0F},
                          ImGuiChildFlags_Borders)) {
        draw_children(context, *document, -1, query);
        if (ImGui::BeginPopupContextWindow(
                "hierarchy_menu", ImGuiPopupFlags_MouseButtonRight |
                                      ImGuiPopupFlags_NoOpenOverItems)) {
            if (ImGui::MenuItem(action_label(EditorAction::AddGroup))) {
                context.actions.request(EditorAction::AddGroup);
            }
            if (ImGui::MenuItem(action_label(EditorAction::AddVox))) {
                context.actions.request(EditorAction::AddVox);
            }
            if (ImGui::MenuItem(action_label(EditorAction::AddLight))) {
                context.actions.request(EditorAction::AddLight);
            }
            if (ImGui::MenuItem(action_label(EditorAction::AddLocation))) {
                context.actions.request(EditorAction::AddLocation);
            }
            if (ImGui::MenuItem(action_label(EditorAction::AddInstance))) {
                context.actions.request(EditorAction::AddInstance);
            }
            ImGui::EndPopup();
        }
    }
    ImGui::EndChild();
}

} // namespace voxel::editor
