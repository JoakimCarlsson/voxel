#include "app/editor_context.hpp"
#include "app/theme.hpp"
#include "document/prefab_edit.hpp"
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
    std::vector<std::int32_t> rows;
    std::array<char, filter_capacity> filter{};
    std::array<char, name_capacity> name{};
    std::int32_t rename_node{-1};
    std::int32_t range_anchor{-1};
    std::int32_t range_target{-1};
    bool rename_focus{false};
};

[[nodiscard]] HierarchyState& state() {
    static HierarchyState value;
    return value;
}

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
    case PrefabNodeKind::Camera:
        return "camera";
    case PrefabNodeKind::Instance:
        break;
    }
    return "instance";
}

void apply_rename(Document& document, std::int32_t node,
                  const std::string& wanted) {
    if (!is_valid_node(document.prefab(), node) || wanted.empty()) {
        return;
    }
    const PrefabNode& source =
        document.prefab().nodes()[static_cast<std::size_t>(node)];
    if (source.name == wanted) {
        return;
    }
    PrefabNode before = source;
    PrefabNode after = source;
    after.name = unique_node_name(document.prefab(), wanted);
    document.apply(std::make_unique<SetNodeCommand>(node, std::move(before),
                                                    std::move(after), "Rename",
                                                    DocumentChange::Node));
}

void select_range(Document& document, std::int32_t anchor,
                  std::int32_t target) {
    const std::vector<std::int32_t>& rows = state().rows;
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
    const std::vector<std::int32_t>& rows = state().rows;
    if (rows.empty()) {
        return;
    }
    const auto found = std::ranges::find(rows, document.selection().primary());
    const auto count = static_cast<std::ptrdiff_t>(rows.size());
    std::ptrdiff_t index =
        found == rows.end() ? (delta > 0 ? -1 : count) : found - rows.begin();
    index = std::clamp<std::ptrdiff_t>(index + delta, 0, count - 1);
    const std::int32_t node = rows[static_cast<std::size_t>(index)];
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
    item(EditorAction::FocusSelection, has_selection);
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
    state().rows.push_back(node);
    const std::string label =
        source.name.empty() ? std::string{"Node"} : source.name;
    const bool renaming = state().rename_node == node;
    const bool open =
        ImGui::TreeNodeEx("##node", flags, "%s", renaming ? "" : label.c_str());

    if (!renaming && ImGui::IsItemClicked() && !ImGui::IsItemToggledOpen()) {
        const ImGuiIO& io = ImGui::GetIO();
        if (io.KeyShift) {
            state().range_anchor = document.selection().primary();
            state().range_target = node;
        } else if (io.KeyCtrl) {
            document.selection().toggle(node);
        } else {
            document.selection().set(node);
        }
    }
    if (!renaming && ImGui::IsItemHovered() &&
        ImGui::IsMouseDoubleClicked(ImGuiMouseButton_Left)) {
        request_hierarchy_rename(node);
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
    if (renaming) {
        if (state().rename_focus) {
            std::snprintf(state().name.data(), state().name.size(), "%s",
                          label.c_str());
            ImGui::SetKeyboardFocusHere();
            state().rename_focus = false;
        }
        ImGui::SetNextItemWidth(-FLT_MIN);
        const bool entered = ImGui::InputText(
            "##rename", state().name.data(), state().name.size(),
            ImGuiInputTextFlags_EnterReturnsTrue |
                ImGuiInputTextFlags_AutoSelectAll);
        if (entered || ImGui::IsItemDeactivated()) {
            state().rename_node = -1;
            apply_rename(document, node, std::string{state().name.data()});
        }
    } else {
        ImGui::PushStyleColor(ImGuiCol_Text, to_vec4(palette().text_disabled));
        ImGui::TextUnformatted(node_kind_name(source.kind));
        ImGui::PopStyleColor();
    }

    if (ImGui::BeginPopupContextItem("node_menu")) {
        if (!document.selection().contains(node)) {
            document.selection().set(node);
        }
        draw_edit_menu(context, document);
        ImGui::EndPopup();
    }

    if (open) {
        draw_children(context, document, node, filter);
        ImGui::TreePop();
    }
    ImGui::PopID();
}

void poll_tree_keys(Document& document, bool game_running) {
    if (state().rename_node >= 0 || ImGui::GetIO().WantTextInput) {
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

void request_hierarchy_rename(std::int32_t node) {
    state().rename_node = node;
    state().rename_focus = true;
}

void draw_hierarchy_panel(EditorContext& context) {
    Document* document = context.document();
    if (document == nullptr) {
        ImGui::TextDisabled("No scene open");
        return;
    }

    ImGui::SetNextItemWidth(-FLT_MIN);
    ImGui::InputTextWithHint("##filter", "Filter", state().filter.data(),
                             state().filter.size());
    const std::string_view query{state().filter.data()};

    if (ImGui::BeginChild("tree", ImVec2{0.0F, 0.0F},
                          ImGuiChildFlags_Borders)) {
        state().rows.clear();
        draw_children(context, *document, -1, query);
        if (state().range_target >= 0) {
            select_range(*document, state().range_anchor, state().range_target);
            state().range_target = -1;
        }
        poll_tree_keys(*document, context.launcher.running());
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
            if (ImGui::MenuItem(action_label(EditorAction::AddCamera))) {
                context.actions.request(EditorAction::AddCamera);
            }
            if (ImGui::MenuItem(action_label(EditorAction::AddLocation))) {
                context.actions.request(EditorAction::AddLocation);
            }
            if (ImGui::MenuItem(action_label(EditorAction::AddInstance))) {
                context.actions.request(EditorAction::AddInstance);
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
