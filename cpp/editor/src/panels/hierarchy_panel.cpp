#include "app/authoring.hpp"
#include "app/console_log.hpp"
#include "app/editor_context.hpp"
#include "app/icons.hpp"
#include "app/theme.hpp"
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
#include <span>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

namespace voxel::editor {
namespace {

constexpr const char* node_payload = "voxel.editor.nodes";
constexpr const char* asset_payload = "voxel.editor.asset";
constexpr std::size_t filter_capacity = 128;
constexpr std::size_t name_capacity = 128;
constexpr float gap_height = 6.0F;
constexpr float badge_radius = 4.0F;
constexpr const char* type_query_prefix = "t:";

/** A visible tree row: its node, parent and position among its siblings. */
struct Row {
    Guid id{};
    Guid parent{};
    std::size_t index{};
};

/** A drop resolved during the draw. Applying it immediately would reorder the
 * tree halfway through walking it, so it is held until the walk is done. */
struct PendingDrop {
    std::vector<Guid> nodes;
    std::string asset;
    Guid parent{};
    std::size_t index{};
    bool wanted{false};
};

/** The panel's persistent state: visible rows, drag, drop and expansion
 * bookkeeping, filter text and rename field. */
struct HierarchyState {
    std::vector<Row> rows;
    std::vector<Guid> dragged;
    PendingDrop drop;
    Guid toggled{};
    std::vector<std::pair<Guid, bool>> open_now;
    std::vector<std::pair<Guid, bool>> pending_open;
    std::array<char, filter_capacity> filter{};
    std::array<char, name_capacity> name{};
    Guid rename_node{};
    Guid range_anchor{};
    Guid range_target{};
    bool rename_focus{false};
};

/** @brief Returns the panel's persistent state. */
[[nodiscard]] HierarchyState& state() {
    static HierarchyState value;
    return value;
}

/** The icon glyph and colour that stand for a node in its row. */
struct Badge {
    const char* glyph{VOXEL_ICON_ENTITY};
    ImU32 color{};
};

/**
 * @brief Picks a node's row icon from what it is, read off its components.
 * @param context Editor state providing the component registry.
 * @param document Document holding the node.
 * @param node Node described.
 * @return The icon of the first registered component type, a prefab or
 * interface icon for instances, or the plain entity icon.
 */
[[nodiscard]] Badge node_badge(const EditorContext& context,
                               const EntityDocument& document,
                               const NodeRef& node) {
    if (node.kind == NodeKind::Instance) {
        const PrefabInstanceRecord* instance = find_instance(document, node.id);
        if (instance != nullptr &&
            instance->prefab.last_known_path.ends_with(".ui")) {
            return Badge{VOXEL_ICON_TEXT, palette().text_secondary};
        }
        return Badge{VOXEL_ICON_PREFAB, palette().accent};
    }
    const EntityRecord* record = find_entity(document, node.id);
    if (record == nullptr || record->components.empty()) {
        return Badge{VOXEL_ICON_ENTITY, palette().text_disabled};
    }
    for (const ComponentRecord& component : record->components) {
        const ComponentTypeDescriptor* type =
            context.components.find(component.type);
        if (type == nullptr) {
            continue;
        }
        const ImU32 color = type->category == "Light"
                                ? palette().warning
                                : palette().text_secondary;
        return Badge{component_glyph(type), color};
    }
    return Badge{VOXEL_ICON_COMPONENT, palette().text_secondary};
}

/**
 * @brief Draws a row icon, or a filled dot of the same colour when the icon
 * font is unavailable.
 * @param badge Glyph and colour.
 */
void draw_badge(const Badge& badge) {
    if (icons_available()) {
        ImGui::PushStyleColor(ImGuiCol_Text, to_vec4(badge.color));
        ImGui::TextUnformatted(badge.glyph);
        ImGui::PopStyleColor();
        return;
    }
    const ImVec2 origin = ImGui::GetCursorScreenPos();
    ImGui::Dummy(ImVec2{badge_radius * 3.0F, ImGui::GetFontSize()});
    ImGui::GetWindowDrawList()->AddCircleFilled(
        ImVec2{origin.x + badge_radius,
               origin.y + (ImGui::GetFontSize() * 0.5F)},
        badge_radius, badge.color);
}

/**
 * @brief Tells whether a node has a component whose label or key matches a
 * query.
 * @param context Editor state providing the component registry.
 * @param document Document holding the node.
 * @param node Node tested; an instance matches the word "prefab".
 * @param query Text matched as a subsequence.
 */
[[nodiscard]] bool matches_type(const EditorContext& context,
                                const EntityDocument& document, Guid node,
                                std::string_view query) {
    const EntityRecord* record = find_entity(document, node);
    if (record == nullptr) {
        return matches_query(query, "prefab");
    }
    return std::ranges::any_of(
        record->components, [&context, query](const ComponentRecord& part) {
            const ComponentTypeDescriptor* type =
                context.components.find(part.type);
            const std::string_view label =
                type == nullptr ? std::string_view{part.type} : type->label;
            return matches_query(query, label) ||
                   matches_query(query, part.type);
        });
}

/**
 * @brief Tells whether a node passes the filter text.
 * @param context Editor state providing the component registry.
 * @param document Document holding the node.
 * @param node Node tested.
 * @param query Filter; a `t:` prefix matches component types, anything else
 * matches the node name.
 */
[[nodiscard]] bool matches_filter(const EditorContext& context,
                                  const EntityDocument& document, Guid node,
                                  std::string_view query) {
    if (query.starts_with(type_query_prefix)) {
        const std::string_view wanted =
            query.substr(std::strlen(type_query_prefix));
        return wanted.empty() || matches_type(context, document, node, wanted);
    }
    return matches_query(query, node_name(document, node));
}

/**
 * @brief Tells whether a node and all of its ancestors are active.
 * @param document Document holding the node.
 * @param node Node tested.
 */
[[nodiscard]] bool inherited_active(const EntityDocument& document, Guid node) {
    for (Guid walk = node; walk.valid(); walk = node_parent(document, walk)) {
        if (!node_active(document, walk)) {
            return false;
        }
    }
    return true;
}

/**
 * @brief Selects every visible row from an anchor to a target, inclusive.
 * @param document Document whose selection changes.
 * @param anchor First row of the range.
 * @param target Last row of the range; selected alone when either row is not
 * visible.
 */
void select_range(Document& document, Guid anchor, Guid target) {
    const std::vector<Row>& rows = state().rows;
    auto begin = std::ranges::find(rows, anchor, &Row::id);
    auto end = std::ranges::find(rows, target, &Row::id);
    if (begin == rows.end() || end == rows.end()) {
        document.selection().set(target);
        return;
    }
    if (begin > end) {
        std::swap(begin, end);
    }
    document.selection().clear();
    for (auto row = begin; row != std::next(end); ++row) {
        document.selection().add(row->id);
    }
    document.selection().add(target);
}

/**
 * @brief Moves the selection up or down the visible rows.
 * @param document Document whose selection changes.
 * @param delta Rows to move, clamped to the list.
 * @param extend True to add the row to the selection instead of replacing it.
 */
void move_selection(Document& document, std::ptrdiff_t delta, bool extend) {
    const std::vector<Row>& rows = state().rows;
    if (rows.empty()) {
        return;
    }
    const auto found =
        std::ranges::find(rows, document.selection().primary(), &Row::id);
    const auto count = static_cast<std::ptrdiff_t>(rows.size());
    std::ptrdiff_t index =
        found == rows.end() ? (delta > 0 ? -1 : count) : found - rows.begin();
    index = std::clamp<std::ptrdiff_t>(index + delta, 0, count - 1);
    const Guid node = rows[static_cast<std::size_t>(index)].id;
    if (extend) {
        document.selection().add(node);
    } else {
        document.selection().set(node);
    }
}

/**
 * @brief Queues opening or closing a node and all its descendants on the next
 * draw.
 * @param document Document holding the nodes.
 * @param root Top of the subtree.
 * @param open True to open, false to close.
 */
void open_subtree(const EntityDocument& document, Guid root, bool open) {
    for (const NodeRef& node : subtree_nodes(document, root)) {
        state().pending_open.emplace_back(node.id, open);
    }
}

/**
 * @brief Lists the nodes carried by a drag: the whole selection when the
 * grabbed row is part of it, otherwise just that row.
 * @param document Document providing the selection.
 * @param grabbed Row the drag began on.
 */
[[nodiscard]] std::vector<Guid> drag_nodes(const Document& document,
                                           Guid grabbed) {
    if (!document.selection().contains(grabbed)) {
        return {grabbed};
    }
    const std::span<const Guid> nodes = document.selection().nodes();
    return std::vector<Guid>{nodes.begin(), nodes.end()};
}

/**
 * @brief Starts a drag from the last row item, recording the dragged nodes and
 * drawing their preview.
 * @param document Document providing the selection.
 * @param node Row dragged.
 * @param label Text shown when a single node is dragged.
 */
void begin_node_drag(Document& document, Guid node, std::string_view label) {
    if (!ImGui::BeginDragDropSource(ImGuiDragDropFlags_None)) {
        return;
    }
    state().dragged = drag_nodes(document, node);
    ImGui::SetDragDropPayload(node_payload, &node, sizeof(node));
    if (state().dragged.size() > 1) {
        ImGui::Text("%zu nodes", state().dragged.size());
    } else {
        ImGui::TextUnformatted(std::string{label}.c_str());
    }
    ImGui::EndDragDropSource();
}

/**
 * @brief Accepts a hierarchy drag or a Project panel asset drag on the last
 * item and holds it as the pending drop.
 * @param parent Node that receives the drop.
 * @param index Child position; an index past the end appends.
 */
void accept_drop(Guid parent, std::size_t index) {
    if (!ImGui::BeginDragDropTarget()) {
        return;
    }
    if (ImGui::AcceptDragDropPayload(node_payload) != nullptr) {
        state().drop = PendingDrop{state().dragged, {}, parent, index, true};
        state().dragged.clear();
    }
    const ImGuiPayload* asset = ImGui::AcceptDragDropPayload(asset_payload);
    if (asset != nullptr && asset->Data != nullptr) {
        state().drop =
            PendingDrop{{},
                        std::string{static_cast<const char*>(asset->Data)},
                        parent,
                        index,
                        true};
    }
    ImGui::EndDragDropTarget();
}

/**
 * @brief Applies and clears the pending drop, instantiating a dropped asset or
 * moving dragged nodes.
 * @param context Editor state providing assets and the console.
 * @param document Document modified.
 */
void apply_drop(EditorContext& context, Document& document) {
    const PendingDrop drop = std::exchange(state().drop, PendingDrop{});
    if (!drop.wanted) {
        return;
    }
    if (!drop.asset.empty()) {
        std::string error;
        const Guid added =
            instantiate_asset(document, context.components, context.assets,
                              drop.asset, drop.parent, error);
        if (!added.valid()) {
            context.console.error(error);
            return;
        }
        const std::array<Guid, 1> one{added};
        move_nodes(document, one, drop.parent, drop.index);
        return;
    }
    move_nodes(document, drop.nodes, drop.parent, drop.index);
}

/**
 * @brief Applies and clears a pending active-state toggle.
 * @param document Document modified.
 */
void apply_toggle(Document& document) {
    const Guid node = std::exchange(state().toggled, Guid{});
    if (!has_node(document.content(), node)) {
        return;
    }
    const std::array<Guid, 1> one{node};
    set_nodes_active(document, one, !node_active(document.content(), node));
}

/**
 * @brief Draws a thin drop strip straddling the top edge of a row, only while a
 * drag runs so it never steals a click and is preferred over the row behind it.
 * @param parent Node that receives the drop.
 * @param index Child position of the drop.
 */
void drop_gap(Guid parent, std::size_t index) {
    if (ImGui::GetDragDropPayload() == nullptr) {
        return;
    }
    const ImVec2 cursor = ImGui::GetCursorPos();
    const float width = std::max(ImGui::GetContentRegionAvail().x, 1.0F);
    ImGui::SetCursorPosY(cursor.y - (gap_height * 0.5F));
    ImGui::PushID(static_cast<int>(index));
    ImGui::InvisibleButton("##gap", ImVec2{width, gap_height});
    accept_drop(parent, index);
    ImGui::PopID();
    ImGui::SetCursorPos(cursor);
}

/**
 * @brief Draws the eye button at the right edge of a row; clicking queues an
 * active toggle.
 * @param node Row the button belongs to.
 * @param active Current active state.
 */
void draw_active_toggle(Guid node, bool active) {
    const char* glyph = active ? VOXEL_ICON_EYE : VOXEL_ICON_EYE_OFF;
    const bool drawn = icons_available();
    const float size =
        drawn ? ImGui::CalcTextSize(glyph).x : ImGui::GetFontSize() * 0.75F;
    const float right = ImGui::GetWindowContentRegionMax().x;
    ImGui::SameLine(right - size - ImGui::GetStyle().FramePadding.x);
    ImGui::PushID("active");
    const ImVec2 origin = ImGui::GetCursorScreenPos();
    ImGui::InvisibleButton("##active", ImVec2{size, ImGui::GetFontSize()});
    const bool hovered = ImGui::IsItemHovered();
    if (ImGui::IsItemClicked()) {
        state().toggled = node;
    }
    const ImU32 color = hovered  ? palette().accent
                        : active ? palette().text_secondary
                                 : palette().text_disabled;
    ImDrawList* draw = ImGui::GetWindowDrawList();
    if (drawn) {
        draw->AddText(origin, color, glyph);
    } else {
        const ImVec2 centre{origin.x + (size * 0.5F),
                            origin.y + (ImGui::GetFontSize() * 0.5F)};
        if (active) {
            draw->AddCircleFilled(centre, size * 0.3F, color);
        }
        draw->AddCircle(centre, size * 0.45F, color, 0, 1.0F);
    }
    ImGui::PopID();
}

/**
 * @brief Draws the context menu items acting on the selection.
 * @param context Editor state receiving the requested actions.
 * @param document Document providing the selection.
 */
void draw_edit_menu(EditorContext& context, const Document& document) {
    const auto item = [&context](EditorAction action, bool enabled) {
        if (ImGui::MenuItem(action_label(action), action_shortcut(action),
                            false, enabled)) {
            context.actions.request(action);
        }
    };
    const bool has_selection = !document.selection().empty();
    item(EditorAction::CutSelection, has_selection);
    item(EditorAction::CopySelection, has_selection);
    item(EditorAction::PasteNodes, !context.clipboard.empty());
    if (ImGui::BeginMenu("Paste Special", !context.clipboard.empty())) {
        item(EditorAction::PasteAsChild, true);
        ImGui::EndMenu();
    }
    ImGui::Separator();
    item(EditorAction::RenameSelection, has_selection);
    item(EditorAction::DuplicateSelection, has_selection);
    item(EditorAction::DeleteSelection, has_selection);
    ImGui::Separator();
    item(EditorAction::SelectChildren, has_selection);
    item(EditorAction::CreateEmptyParent, has_selection);
    item(EditorAction::SetAsFirstSibling, has_selection);
    item(EditorAction::SetAsLastSibling, has_selection);
    ImGui::Separator();
    item(EditorAction::FocusSelection, has_selection);
    item(EditorAction::SaveSelectionAsPrefab, has_selection);
}

/**
 * @brief Draws a node's tree row, with selection, rename, drag and drop,
 * context menu and, when open, its children.
 * @param context Editor state.
 * @param document Document drawn.
 * @param node Node drawn.
 * @param index Position among its siblings.
 * @param filter Filter text passed to the children.
 */
void draw_node(EditorContext& context, Document& document, const NodeRef& node,
               std::size_t index, std::string_view filter);

/**
 * @brief Draws all children of a node followed by a trailing drop strip.
 * @param context Editor state.
 * @param document Document drawn.
 * @param parent Node whose children are drawn; empty for the document root.
 * @param filter Filter text passed to each child.
 */
void draw_children(EditorContext& context, Document& document, Guid parent,
                   std::string_view filter) {
    const std::vector<NodeRef> children =
        child_nodes(document.content(), parent);
    std::size_t index = 0;
    for (const NodeRef& child : children) {
        draw_node(context, document, child, index, filter);
        ++index;
    }
    drop_gap(parent, children.size());
}

/**
 * @brief Draws a row's icon and, unless it is being renamed, its name dimmed
 * when inactive and highlighted for prefab instances.
 * @param context Editor state.
 * @param document Document providing the name.
 * @param node Row drawn.
 * @param renaming True while the rename field replaces the name.
 * @param active Inherited active state.
 */
void draw_row_label(EditorContext& context, const Document& document,
                    const NodeRef& node, bool renaming, bool active) {
    const std::string label{node_name(document.content(), node.id)};
    const std::string shown = label.empty() ? std::string{"Entity"} : label;
    draw_badge(node_badge(context, document.content(), node));
    if (renaming) {
        return;
    }
    ImGui::SameLine(0.0F, ImGui::GetStyle().ItemInnerSpacing.x);
    const ImU32 color = !active ? palette().text_disabled
                        : node_badge(context, document.content(), node).color ==
                                palette().accent
                            ? palette().accent
                            : palette().text;
    ImGui::PushStyleColor(ImGuiCol_Text, to_vec4(color));
    ImGui::TextUnformatted(shown.c_str());
    ImGui::PopStyleColor();
}

/**
 * @brief Draws the inline rename field and commits the rename when it is
 * confirmed or loses focus.
 * @param document Document modified.
 * @param node Node renamed.
 */
void draw_rename_field(Document& document, Guid node) {
    if (state().rename_focus) {
        std::snprintf(state().name.data(), state().name.size(), "%s",
                      std::string{node_name(document.content(), node)}.c_str());
        ImGui::SetKeyboardFocusHere();
        state().rename_focus = false;
    }
    ImGui::SameLine(0.0F, ImGui::GetStyle().ItemInnerSpacing.x);
    ImGui::SetNextItemWidth(-FLT_MIN);
    const bool entered =
        ImGui::InputText("##rename", state().name.data(), state().name.size(),
                         ImGuiInputTextFlags_EnterReturnsTrue |
                             ImGuiInputTextFlags_AutoSelectAll);
    if (entered || ImGui::IsItemDeactivated()) {
        state().rename_node = Guid{};
        rename_node(document, node, std::string{state().name.data()});
    }
}

/**
 * @brief Applies a click on the last item to the selection: shift selects a
 * range, control toggles, otherwise replaces.
 * @param document Document whose selection changes.
 * @param node Row clicked.
 */
void handle_row_click(Document& document, Guid node) {
    if (!ImGui::IsItemClicked() || ImGui::IsItemToggledOpen()) {
        return;
    }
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

void draw_node(EditorContext& context, Document& document, const NodeRef& node,
               std::size_t index, std::string_view filter) {
    const std::vector<NodeRef> children =
        child_nodes(document.content(), node.id);
    const Guid parent = node_parent(document.content(), node.id);

    ImGui::PushID(to_string(node.id).c_str());
    drop_gap(parent, index);
    state().rows.push_back(Row{node.id, parent, index});

    ImGuiTreeNodeFlags flags =
        ImGuiTreeNodeFlags_OpenOnArrow | ImGuiTreeNodeFlags_SpanAvailWidth |
        ImGuiTreeNodeFlags_AllowOverlap | ImGuiTreeNodeFlags_DefaultOpen;
    if (children.empty()) {
        flags |= ImGuiTreeNodeFlags_Leaf;
    }
    if (document.selection().contains(node.id)) {
        flags |= ImGuiTreeNodeFlags_Selected;
    }
    for (const auto& [wanted, open] : state().open_now) {
        if (wanted == node.id) {
            ImGui::SetNextItemOpen(open);
        }
    }

    const bool renaming = state().rename_node == node.id;
    const bool active = inherited_active(document.content(), node.id);
    const bool open = ImGui::TreeNodeEx("##node", flags, "%s", "");

    if (ImGui::IsItemToggledOpen() && ImGui::GetIO().KeyAlt) {
        open_subtree(document.content(), node.id, open);
    }
    if (!renaming) {
        handle_row_click(document, node.id);
        if (ImGui::IsItemHovered() &&
            ImGui::IsMouseDoubleClicked(ImGuiMouseButton_Left)) {
            request_hierarchy_rename(node.id);
        }
        if (ImGui::IsItemClicked(ImGuiMouseButton_Right) &&
            !document.selection().contains(node.id)) {
            document.selection().set(node.id);
        }
        ImGui::OpenPopupOnItemClick("node_menu",
                                    ImGuiPopupFlags_MouseButtonRight);
        accept_drop(node.id, sibling_count(document.content(), node.id));
        begin_node_drag(document, node.id,
                        node_name(document.content(), node.id));
    }

    ImGui::SameLine(0.0F, 0.0F);
    draw_row_label(context, document, node, renaming, active);
    if (renaming) {
        draw_rename_field(document, node.id);
    } else {
        draw_active_toggle(node.id, node_active(document.content(), node.id));
    }

    if (ImGui::BeginPopup("node_menu")) {
        draw_edit_menu(context, document);
        ImGui::Separator();
        draw_create_menu(context, EditorAction::AddChildEntity, true);
        ImGui::EndPopup();
    }

    if (open) {
        draw_children(context, document, node.id, filter);
        ImGui::TreePop();
    }
    ImGui::PopID();
}

/**
 * @brief Lists the nodes matching the filter as a flat list instead of a tree.
 * @param context Editor state.
 * @param document Document drawn.
 * @param filter Non-empty filter text.
 */
void draw_matches(EditorContext& context, Document& document,
                  std::string_view filter) {
    for (const NodeRef& node : node_order(document.content())) {
        if (!matches_filter(context, document.content(), node.id, filter)) {
            continue;
        }
        ImGui::PushID(to_string(node.id).c_str());
        state().rows.push_back(
            Row{node.id, node_parent(document.content(), node.id), 0});
        const bool selected = document.selection().contains(node.id);
        const bool renaming = state().rename_node == node.id;
        static_cast<void>(ImGui::Selectable("##match", selected,
                                            ImGuiSelectableFlags_AllowOverlap));
        if (!renaming) {
            handle_row_click(document, node.id);
            if (ImGui::IsItemHovered() &&
                ImGui::IsMouseDoubleClicked(ImGuiMouseButton_Left)) {
                request_hierarchy_rename(node.id);
            }
            if (ImGui::IsItemClicked(ImGuiMouseButton_Right) &&
                !document.selection().contains(node.id)) {
                document.selection().set(node.id);
            }
            ImGui::OpenPopupOnItemClick("match_menu",
                                        ImGuiPopupFlags_MouseButtonRight);
        }
        ImGui::SameLine(0.0F, 0.0F);
        draw_row_label(context, document, node, renaming,
                       inherited_active(document.content(), node.id));
        if (renaming) {
            draw_rename_field(document, node.id);
        }
        if (ImGui::BeginPopup("match_menu")) {
            draw_edit_menu(context, document);
            ImGui::EndPopup();
        }
        ImGui::PopID();
    }
}

/**
 * @brief Handles tree keyboard navigation while the panel is focused: arrows
 * move and expand, H toggles active and Escape clears the selection.
 * @param context Editor state receiving requested actions.
 * @param document Document whose selection changes.
 * @param game_running True while the game runs, which keeps Escape from
 * clearing the selection.
 */
void poll_tree_keys(EditorContext& context, Document& document,
                    bool game_running) {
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
    const Guid primary = document.selection().primary();
    if (has_node(document.content(), primary)) {
        if (ImGui::IsKeyPressed(ImGuiKey_RightArrow, true)) {
            state().pending_open.emplace_back(primary, true);
        }
        if (ImGui::IsKeyPressed(ImGuiKey_LeftArrow, true)) {
            state().pending_open.emplace_back(primary, false);
        }
        if (ImGui::IsKeyPressed(ImGuiKey_H, false)) {
            context.actions.request(EditorAction::ToggleActive);
        }
    }
    if (!game_running && ImGui::IsKeyPressed(ImGuiKey_Escape)) {
        document.selection().clear();
    }
}

/**
 * @brief Draws the Create menu button and the filter field.
 * @param context Editor state.
 */
void draw_toolbar(EditorContext& context) {
    if (ImGui::Button(icons_available() ? VOXEL_ICON_PLUS "  Create"
                                        : "+ Create")) {
        ImGui::OpenPopup("create_menu");
    }
    if (ImGui::BeginPopup("create_menu")) {
        draw_create_menu(context, EditorAction::AddEntity, true);
        ImGui::EndPopup();
    }
    ImGui::SameLine();
    ImGui::SetNextItemWidth(-FLT_MIN);
    ImGui::InputTextWithHint("##filter",
                             icons_available() ? VOXEL_ICON_SEARCH
                                 "  Filter, or t:Light"
                                               : "Filter, or t:Light",
                             state().filter.data(), state().filter.size());
}

/**
 * @brief Draws the framed document root row with its menu and drop target, and
 * the tree below it.
 * @param context Editor state.
 * @param document Document drawn.
 * @param filter Filter text passed to the children.
 */
void draw_root_row(EditorContext& context, Document& document,
                   std::string_view filter) {
    const ImGuiTreeNodeFlags flags =
        ImGuiTreeNodeFlags_OpenOnArrow | ImGuiTreeNodeFlags_SpanAvailWidth |
        ImGuiTreeNodeFlags_DefaultOpen | ImGuiTreeNodeFlags_Framed;
    ImGui::PushID("document_root");
    const std::string root = std::string{icon(VOXEL_ICON_SCENE)} +
                             (icons_available() ? "  " : "") +
                             document.tab_label();
    const bool expanded =
        ImGui::TreeNodeEx("##root", flags, "%s", root.c_str());
    accept_drop(Guid{}, sibling_count(document.content(), Guid{}));
    ImGui::OpenPopupOnItemClick("root_menu", ImGuiPopupFlags_MouseButtonRight);
    if (ImGui::BeginPopup("root_menu")) {
        draw_create_menu(context, EditorAction::AddEntity, true);
        ImGui::Separator();
        if (ImGui::MenuItem(action_label(EditorAction::PasteNodes),
                            action_shortcut(EditorAction::PasteNodes), false,
                            !context.clipboard.empty())) {
            context.actions.request(EditorAction::PasteNodes);
        }
        ImGui::EndPopup();
    }
    if (expanded) {
        draw_children(context, document, Guid{}, filter);
        ImGui::TreePop();
    }
    ImGui::PopID();
}

} // namespace

const char* component_glyph(const ComponentTypeDescriptor* type) {
    if (type == nullptr) {
        return VOXEL_ICON_COMPONENT;
    }
    if (type->key == component_keys::directional_light) {
        return VOXEL_ICON_SUN;
    }
    if (type->key == component_keys::point_light) {
        return VOXEL_ICON_BULB;
    }
    if (type->key == component_keys::spot_light) {
        return VOXEL_ICON_LAMP;
    }
    if (type->key == component_keys::camera) {
        return VOXEL_ICON_CAMERA;
    }
    if (type->key == component_keys::audio_source) {
        return VOXEL_ICON_AUDIO;
    }
    if (type->key == component_keys::audio_listener) {
        return VOXEL_ICON_LISTENER;
    }
    if (type->key == component_keys::audio_zone) {
        return VOXEL_ICON_ZONE;
    }
    if (type->key == component_keys::particle_emitter) {
        return VOXEL_ICON_PARTICLES;
    }
    if (type->key == component_keys::voxel_model ||
        type->key == component_keys::voxel_body) {
        return VOXEL_ICON_VOXEL;
    }
    if (type->source == ComponentSource::Game) {
        return VOXEL_ICON_SCRIPT;
    }
    return VOXEL_ICON_COMPONENT;
}

void request_hierarchy_rename(Guid node) {
    state().rename_node = node;
    state().rename_focus = true;
}

void draw_create_menu(EditorContext& context, EditorAction action,
                      bool enabled) {
    const auto create = [&context, action](const CreateEntry& entry) {
        if (ImGui::MenuItem(entry.label.c_str())) {
            context.actions.request(action, entry.type);
        }
    };
    const std::vector<CreateEntry> entries = create_entries(context.components);
    if (!enabled) {
        ImGui::BeginDisabled();
    }
    if (ImGui::MenuItem(action_label(action), action_shortcut(action))) {
        context.actions.request(action);
    }
    ImGui::Separator();
    for (const CreateEntry& entry : entries) {
        if (entry.category.empty()) {
            create(entry);
        }
    }
    std::vector<std::string> categories;
    for (const CreateEntry& entry : entries) {
        if (!entry.category.empty() &&
            std::ranges::find(categories, entry.category) == categories.end()) {
            categories.push_back(entry.category);
        }
    }
    for (const std::string& category : categories) {
        if (!ImGui::BeginMenu(category.c_str())) {
            continue;
        }
        for (const CreateEntry& entry : entries) {
            if (entry.category == category) {
                create(entry);
            }
        }
        ImGui::EndMenu();
    }
    if (!enabled) {
        ImGui::EndDisabled();
    }
}

void draw_hierarchy_panel(EditorContext& context) {
    Document* document = context.document();
    if (document == nullptr) {
        ImGui::TextDisabled("No document open");
        return;
    }

    draw_toolbar(context);
    const std::string_view query{state().filter.data()};

    if (ImGui::BeginChild("tree", ImVec2{0.0F, 0.0F},
                          ImGuiChildFlags_Borders)) {
        state().rows.clear();
        state().open_now.clear();
        state().open_now.swap(state().pending_open);
        if (query.empty()) {
            draw_root_row(context, *document, query);
        } else {
            draw_matches(context, *document, query);
        }

        if (state().range_target.valid()) {
            select_range(*document, state().range_anchor, state().range_target);
            state().range_target = Guid{};
        }
        poll_tree_keys(context, *document, context.launcher.running());

        if (ImGui::BeginPopupContextWindow(
                "hierarchy_menu", ImGuiPopupFlags_MouseButtonRight |
                                      ImGuiPopupFlags_NoOpenOverItems)) {
            draw_create_menu(context, EditorAction::AddEntity, true);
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
    apply_drop(context, *document);
    apply_toggle(*document);
}

} // namespace voxel::editor
