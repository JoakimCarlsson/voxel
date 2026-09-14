#include "app/editor_context.hpp"
#include "app/theme.hpp"
#include "document/document_edit.hpp"
#include "panels/panels.hpp"
#include "panels/search.hpp"
#include "run/game_launcher.hpp"

#include <algorithm>
#include <array>
#include <cstddef>
#include <cstdio>
#include <cstring>
#include <imgui.h>
#include <iterator>
#include <memory>
#include <string>
#include <vector>

namespace voxel::editor {
namespace {

constexpr const char* drag_payload = "voxel.editor.node";
constexpr std::size_t filter_capacity = 128;
constexpr std::size_t name_capacity = 128;

struct HierarchyState {
    std::vector<Guid> rows;
    std::array<char, filter_capacity> filter{};
    std::array<char, name_capacity> name{};
    Guid rename_node{};
    Guid range_anchor{};
    Guid range_target{};
    bool rename_focus{false};
};

[[nodiscard]] HierarchyState& state() {
    static HierarchyState value;
    return value;
}

[[nodiscard]] std::string node_summary(const EntityDocument& document,
                                       const NodeRef& node) {
    if (node.kind == NodeKind::Instance) {
        return "prefab";
    }
    const EntityRecord* record = find_entity(document, node.id);
    if (record == nullptr || record->components.empty()) {
        return "entity";
    }
    if (record->components.size() == 1) {
        return record->components.front().type;
    }
    return std::to_string(record->components.size()) + " components";
}

void apply_rename(Document& document, Guid node, const std::string& wanted) {
    if (!has_node(document.content(), node) || wanted.empty()) {
        return;
    }
    if (node_name(document.content(), node) == wanted) {
        return;
    }
    if (const EntityRecord* record = find_entity(document.content(), node)) {
        EntityRecord after = *record;
        after.name = wanted;
        document.apply(std::make_unique<SetEntityCommand>(
            *record, std::move(after), "Rename", DocumentChange::Node));
        return;
    }
    const PrefabInstanceRecord* record =
        find_instance(document.content(), node);
    if (record == nullptr) {
        return;
    }
    PrefabInstanceRecord after = *record;
    after.name = wanted;
    document.apply(std::make_unique<SetInstanceCommand>(
        *record, std::move(after), "Rename", DocumentChange::Node));
}

void reparent(Document& document, Guid node, Guid parent) {
    if (node == parent || is_ancestor(document.content(), node, parent)) {
        return;
    }
    DocumentState next = document.state();
    set_node_parent(next.content, node, parent, true);
    if (next.content == document.content()) {
        return;
    }
    document.apply(std::make_unique<ReplaceStateCommand>(std::move(next),
                                                         "Reparent", node));
}

void select_range(Document& document, Guid anchor, Guid target) {
    const std::vector<Guid>& rows = state().rows;
    auto begin = std::ranges::find(rows, anchor);
    auto end = std::ranges::find(rows, target);
    if (begin == rows.end() || end == rows.end()) {
        document.selection().set(target);
        return;
    }
    if (begin > end) {
        std::swap(begin, end);
    }
    document.selection().clear();
    for (auto row = begin; row != std::next(end); ++row) {
        document.selection().add(*row);
    }
    document.selection().add(target);
}

void move_selection(Document& document, std::ptrdiff_t delta, bool extend) {
    const std::vector<Guid>& rows = state().rows;
    if (rows.empty()) {
        return;
    }
    const auto found = std::ranges::find(rows, document.selection().primary());
    const auto count = static_cast<std::ptrdiff_t>(rows.size());
    std::ptrdiff_t index =
        found == rows.end() ? (delta > 0 ? -1 : count) : found - rows.begin();
    index = std::clamp<std::ptrdiff_t>(index + delta, 0, count - 1);
    const Guid node = rows[static_cast<std::size_t>(index)];
    if (extend) {
        document.selection().add(node);
    } else {
        document.selection().set(node);
    }
}

void draw_edit_menu(EditorContext& context, const Document& document) {
    const auto item = [&context](EditorAction action, bool enabled) {
        if (ImGui::MenuItem(action_label(action), action_shortcut(action),
                            false, enabled)) {
            context.actions.request(action);
        }
    };
    const bool has_selection = !document.selection().empty();
    item(EditorAction::CopySelection, has_selection);
    item(EditorAction::CutSelection, has_selection);
    item(EditorAction::PasteNodes, !context.clipboard.empty());
    ImGui::Separator();
    item(EditorAction::DuplicateSelection, has_selection);
    item(EditorAction::RenameSelection, has_selection);
    item(EditorAction::DeleteSelection, has_selection);
    ImGui::Separator();
    item(EditorAction::SaveSelectionAsPrefab, has_selection);
    ImGui::Separator();
    item(EditorAction::FocusSelection, has_selection);
}

void draw_node(EditorContext& context, Document& document, const NodeRef& node,
               std::string_view filter);

void draw_children(EditorContext& context, Document& document, Guid parent,
                   std::string_view filter) {
    for (const NodeRef& child : child_nodes(document.content(), parent)) {
        draw_node(context, document, child, filter);
    }
}

void draw_node(EditorContext& context, Document& document, const NodeRef& node,
               std::string_view filter) {
    const std::string label{node_name(document.content(), node.id)};
    const std::vector<NodeRef> children =
        child_nodes(document.content(), node.id);

    if (!filter.empty() && !matches_query(filter, label) && children.empty()) {
        return;
    }

    ImGuiTreeNodeFlags flags = ImGuiTreeNodeFlags_OpenOnArrow |
                               ImGuiTreeNodeFlags_SpanAvailWidth |
                               ImGuiTreeNodeFlags_DefaultOpen;
    if (children.empty()) {
        flags |= ImGuiTreeNodeFlags_Leaf;
    }
    if (document.selection().contains(node.id)) {
        flags |= ImGuiTreeNodeFlags_Selected;
    }

    ImGui::PushID(to_string(node.id).c_str());
    state().rows.push_back(node.id);
    const std::string shown = label.empty() ? std::string{"Entity"} : label;
    const bool renaming = state().rename_node == node.id;
    const bool open =
        ImGui::TreeNodeEx("##node", flags, "%s", renaming ? "" : shown.c_str());

    if (!renaming && ImGui::IsItemClicked() && !ImGui::IsItemToggledOpen()) {
        const ImGuiIO& io = ImGui::GetIO();
        if (io.KeyShift) {
            state().range_anchor = document.selection().primary();
            state().range_target = node.id;
        } else if (io.KeyCtrl) {
            document.selection().toggle(node.id);
        } else {
            document.selection().set(node.id);
        }
    }
    if (!renaming && ImGui::IsItemHovered() &&
        ImGui::IsMouseDoubleClicked(ImGuiMouseButton_Left)) {
        request_hierarchy_rename(node.id);
    }

    if (ImGui::BeginDragDropSource(ImGuiDragDropFlags_None)) {
        const Guid moved = node.id;
        ImGui::SetDragDropPayload(drag_payload, &moved, sizeof(moved));
        ImGui::TextUnformatted(shown.c_str());
        ImGui::EndDragDropSource();
    }
    if (ImGui::BeginDragDropTarget()) {
        const ImGuiPayload* payload =
            ImGui::AcceptDragDropPayload(drag_payload);
        if (payload != nullptr &&
            payload->DataSize == static_cast<int>(sizeof(Guid))) {
            Guid moved{};
            std::memcpy(&moved, payload->Data, sizeof(moved));
            reparent(document, moved, node.id);
        }
        ImGui::EndDragDropTarget();
    }

    ImGui::SameLine();
    if (renaming) {
        if (state().rename_focus) {
            std::snprintf(state().name.data(), state().name.size(), "%s",
                          shown.c_str());
            ImGui::SetKeyboardFocusHere();
            state().rename_focus = false;
        }
        ImGui::SetNextItemWidth(-FLT_MIN);
        const bool entered = ImGui::InputText(
            "##rename", state().name.data(), state().name.size(),
            ImGuiInputTextFlags_EnterReturnsTrue |
                ImGuiInputTextFlags_AutoSelectAll);
        if (entered || ImGui::IsItemDeactivated()) {
            state().rename_node = Guid{};
            apply_rename(document, node.id, std::string{state().name.data()});
        }
    } else {
        ImGui::PushStyleColor(ImGuiCol_Text, to_vec4(palette().text_disabled));
        ImGui::TextUnformatted(node_summary(document.content(), node).c_str());
        ImGui::PopStyleColor();
    }

    if (ImGui::BeginPopupContextItem("node_menu")) {
        if (!document.selection().contains(node.id)) {
            document.selection().set(node.id);
        }
        draw_edit_menu(context, document);
        ImGui::EndPopup();
    }

    if (open) {
        draw_children(context, document, node.id, filter);
        ImGui::TreePop();
    }
    ImGui::PopID();
}

void poll_tree_keys(Document& document, bool game_running) {
    if (state().rename_node.valid() || ImGui::GetIO().WantTextInput) {
        return;
    }
    if (!ImGui::IsWindowFocused(ImGuiFocusedFlags_RootAndChildWindows)) {
        return;
    }
    const bool extend = ImGui::GetIO().KeyShift;
    if (ImGui::IsKeyPressed(ImGuiKey_DownArrow, true)) {
        move_selection(document, 1, extend);
    }
    if (ImGui::IsKeyPressed(ImGuiKey_UpArrow, true)) {
        move_selection(document, -1, extend);
    }
    if (!game_running && ImGui::IsKeyPressed(ImGuiKey_Escape)) {
        document.selection().clear();
    }
}

} // namespace

void request_hierarchy_rename(Guid node) {
    state().rename_node = node;
    state().rename_focus = true;
}

void draw_hierarchy_panel(EditorContext& context) {
    Document* document = context.document();
    if (document == nullptr) {
        ImGui::TextDisabled("No document open");
        return;
    }

    ImGui::SetNextItemWidth(-FLT_MIN);
    ImGui::InputTextWithHint("##filter", "Filter", state().filter.data(),
                             state().filter.size());
    const std::string_view query{state().filter.data()};

    if (ImGui::BeginChild("tree", ImVec2{0.0F, 0.0F},
                          ImGuiChildFlags_Borders)) {
        state().rows.clear();
        const ImGuiTreeNodeFlags root_flags =
            ImGuiTreeNodeFlags_OpenOnArrow | ImGuiTreeNodeFlags_SpanAvailWidth |
            ImGuiTreeNodeFlags_DefaultOpen | ImGuiTreeNodeFlags_Framed;
        ImGui::PushID("document_root");
        const std::string root = document->tab_label();
        const bool expanded =
            ImGui::TreeNodeEx("##root", root_flags, "%s", root.c_str());
        if (ImGui::BeginDragDropTarget()) {
            const ImGuiPayload* payload =
                ImGui::AcceptDragDropPayload(drag_payload);
            if (payload != nullptr &&
                payload->DataSize == static_cast<int>(sizeof(Guid))) {
                Guid moved{};
                std::memcpy(&moved, payload->Data, sizeof(moved));
                reparent(*document, moved, Guid{});
            }
            ImGui::EndDragDropTarget();
        }
        if (expanded) {
            draw_children(context, *document, Guid{}, query);
            ImGui::TreePop();
        }
        ImGui::PopID();
        if (state().range_target.valid()) {
            select_range(*document, state().range_anchor, state().range_target);
            state().range_target = Guid{};
        }
        poll_tree_keys(*document, context.launcher.running());
        if (ImGui::BeginPopupContextWindow(
                "hierarchy_menu", ImGuiPopupFlags_MouseButtonRight |
                                      ImGuiPopupFlags_NoOpenOverItems)) {
            if (ImGui::MenuItem(action_label(EditorAction::AddEntity))) {
                context.actions.request(EditorAction::AddEntity);
            }
            ImGui::Separator();
            if (ImGui::MenuItem(action_label(EditorAction::PasteNodes),
                                action_shortcut(EditorAction::PasteNodes),
                                false, !context.clipboard.empty())) {
                context.actions.request(EditorAction::PasteNodes);
            }
            ImGui::EndPopup();
        }
    }
    ImGui::EndChild();
}

} // namespace voxel::editor
