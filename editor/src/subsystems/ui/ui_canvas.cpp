#include "subsystems/ui/ui_canvas.hpp"

#include "app/authoring.hpp"
#include "app/console_log.hpp"
#include "app/editor_context.hpp"
#include "app/settings.hpp"
#include "app/subsystem.hpp"
#include "app/theme.hpp"
#include "subsystems/ui/ui_layout.hpp"
#include "viewport/viewport.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <imgui.h>
#include <memory>
#include <string>
#include <unordered_map>
#include <utility>
#include <vector>
#include <voxel/scene.hpp>

namespace voxel::editor {
namespace {

constexpr float handle_extent = 4.0F;
constexpr float anchor_extent = 5.0F;
constexpr float grab_pixels = 7.0F;
constexpr float ruler_thickness = 18.0F;
constexpr float ruler_step = 50.0F;
constexpr float ruler_tick = 5.0F;
constexpr float safe_fraction = 0.05F;
constexpr float snap_pixels = 7.0F;
constexpr float minimum_extent = 1.0F;
constexpr float drag_threshold_pixels = 4.0F;
constexpr float grid_minimum_pixels = 4.0F;
constexpr float overlay_margin = 0.6F;
constexpr float overlay_alpha = 0.85F;
constexpr int guide_alpha = 150;
constexpr int grid_alpha = 40;
constexpr int safe_alpha = 70;

/** The left, top, right and bottom edge positions of a rectangle. */
using Edges = std::array<float, side_count>;

/** A grab point on the selected control: its body, an edge or corner, or one of
 * its anchors. */
enum class Handle : std::uint8_t {
    None,
    Body,
    Left,
    Top,
    Right,
    Bottom,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    AnchorLeft,
    AnchorTop,
    AnchorRight,
    AnchorBottom,
};

/**
 * @brief Tells whether dragging a handle moves the left edge.
 * @param handle Handle dragged.
 */
[[nodiscard]] bool moves_left(Handle handle) noexcept {
    return handle == Handle::Left || handle == Handle::TopLeft ||
           handle == Handle::BottomLeft;
}

/**
 * @brief Tells whether dragging a handle moves the right edge.
 * @param handle Handle dragged.
 */
[[nodiscard]] bool moves_right(Handle handle) noexcept {
    return handle == Handle::Right || handle == Handle::TopRight ||
           handle == Handle::BottomRight;
}

/**
 * @brief Tells whether dragging a handle moves the top edge.
 * @param handle Handle dragged.
 */
[[nodiscard]] bool moves_top(Handle handle) noexcept {
    return handle == Handle::Top || handle == Handle::TopLeft ||
           handle == Handle::TopRight;
}

/**
 * @brief Tells whether dragging a handle moves the bottom edge.
 * @param handle Handle dragged.
 */
[[nodiscard]] bool moves_bottom(Handle handle) noexcept {
    return handle == Handle::Bottom || handle == Handle::BottomLeft ||
           handle == Handle::BottomRight;
}

/**
 * @brief Tells whether a handle is one of the four anchor handles.
 * @param handle Handle tested.
 */
[[nodiscard]] bool is_anchor(Handle handle) noexcept {
    return handle == Handle::AnchorLeft || handle == Handle::AnchorTop ||
           handle == Handle::AnchorRight || handle == Handle::AnchorBottom;
}

/**
 * @brief Maps an anchor handle to its side index.
 * @param handle Anchor handle; any other value maps to the bottom side.
 * @return One of the `side_*` indices.
 */
[[nodiscard]] std::size_t anchor_side(Handle handle) noexcept {
    if (handle == Handle::AnchorLeft) {
        return side_left;
    }
    if (handle == Handle::AnchorTop) {
        return side_top;
    }
    if (handle == Handle::AnchorRight) {
        return side_right;
    }
    return side_bottom;
}

/**
 * @brief Picks the mouse cursor shown over a handle.
 * @param handle Handle hovered.
 * @return A resize cursor for edges and corners, otherwise the arrow.
 */
[[nodiscard]] ImGuiMouseCursor cursor_for(Handle handle) noexcept {
    if (handle == Handle::Left || handle == Handle::Right) {
        return ImGuiMouseCursor_ResizeEW;
    }
    if (handle == Handle::Top || handle == Handle::Bottom) {
        return ImGuiMouseCursor_ResizeNS;
    }
    if (handle == Handle::TopLeft || handle == Handle::BottomRight) {
        return ImGuiMouseCursor_ResizeNWSE;
    }
    if (handle == Handle::TopRight || handle == Handle::BottomLeft) {
        return ImGuiMouseCursor_ResizeNESW;
    }
    return ImGuiMouseCursor_Arrow;
}

/**
 * @brief Converts an engine vector to an ImGui vector.
 * @param value Vector converted.
 */
[[nodiscard]] ImVec2 at(Vec2 value) noexcept {
    return ImVec2{value.x, value.y};
}

/**
 * @brief Replaces the alpha of a packed colour.
 * @param color Packed colour.
 * @param alpha New alpha, 0 to 255.
 * @return The adjusted colour.
 */
[[nodiscard]] ImU32 faded(ImU32 color, int alpha) noexcept {
    return (color & 0x00FFFFFFU) |
           (static_cast<ImU32>(alpha) << IM_COL32_A_SHIFT);
}

/**
 * @brief Tells whether the pointer is within grabbing distance of a screen
 * point on both axes.
 * @param pointer Pointer position in pixels.
 * @param target Point tested in pixels.
 */
[[nodiscard]] bool near_point(Vec2 pointer, Vec2 target) noexcept {
    return std::fabs(pointer.x - target.x) <= grab_pixels &&
           std::fabs(pointer.y - target.y) <= grab_pixels;
}

/**
 * @brief Maps each realized UI control of the scene to the authored node it
 * came from.
 * @param scene Scene holding the controls.
 * @param preview Mapping between scene entities and authored nodes.
 * @return The control to node map; controls without a node are omitted.
 */
[[nodiscard]] std::unordered_map<const ui::Control*, Guid>
control_nodes(const Scene& scene, const authoring::Preview& preview) {
    std::unordered_map<const ui::Control*, Guid> nodes;
    for (const EntityHandle entity : scene.entities()) {
        const ui::Control* control = scene.find_ui_control(entity);
        if (control == nullptr) {
            continue;
        }
        const Guid node = preview.node_for(entity);
        if (node.valid()) {
            nodes.emplace(control, node);
        }
    }
    return nodes;
}

/** The control found under the pointer and its area. */
struct Hit {
    ui::Control* control{};
    float area{};
};

/**
 * @brief Finds the smallest visible, authored control containing a point,
 * searching a control and its descendants.
 * @param control Root of the search.
 * @param pointer Point tested in screen space.
 * @param nodes Authored controls; others are skipped.
 * @param best Updated with the smallest containing control, later siblings
 * winning ties.
 */
void hit_test(ui::Control& control, Vec2 pointer,
              const std::unordered_map<const ui::Control*, Guid>& nodes,
              Hit& best) {
    if (!control.visible()) {
        return;
    }
    const Rect2 rect = control.global_rect();
    if (rect.contains(pointer) && nodes.contains(&control)) {
        const float area = rect.size.x * rect.size.y;
        if (best.control == nullptr || area <= best.area) {
            best = Hit{&control, area};
        }
    }
    for (const std::unique_ptr<ui::Control>& child : control.children()) {
        hit_test(*child, pointer, nodes, best);
    }
}

/**
 * @brief Finds the UI component of a node.
 * @param document Document searched.
 * @param registry Component registry deciding which types are UI components.
 * @param node Node to inspect.
 * @return The first UI component, or null when the node or component is
 * missing.
 */
[[nodiscard]] const ComponentRecord*
ui_component(const EntityDocument& document, const ComponentRegistry& registry,
             Guid node) {
    const EntityRecord* entity = find_entity(document, node);
    if (entity == nullptr) {
        return nullptr;
    }
    for (const ComponentRecord& component : entity->components) {
        if (is_ui_component(registry, component.type)) {
            return &component;
        }
    }
    return nullptr;
}

/**
 * @brief Tells whether a node's parent is a UI container, which then lays the
 * node out.
 * @param document Document searched.
 * @param node Node tested.
 */
[[nodiscard]] bool container_owned(const EntityDocument& document, Guid node) {
    const EntityRecord* parent =
        find_entity(document, node_parent(document, node));
    if (parent == nullptr) {
        return false;
    }
    return std::ranges::any_of(parent->components,
                               [](const ComponentRecord& component) {
                                   return is_ui_container(component.type);
                               });
}

/**
 * @brief Gathers the edge positions of authored controls as snapping targets,
 * in reference units.
 * @param control Root of the search.
 * @param nodes Authored controls; others contribute nothing.
 * @param skip Control excluded together with its descendants, normally the one
 * being dragged.
 * @param area Letterboxed screen area of the interface.
 * @param scale Screen pixels per reference unit.
 * @param horizontal Receives left, centre and right positions.
 * @param vertical Receives top, centre and bottom positions.
 */
void collect_candidates(
    const ui::Control& control,
    const std::unordered_map<const ui::Control*, Guid>& nodes,
    const ui::Control* skip, const Rect2& area, float scale,
    std::vector<float>& horizontal, std::vector<float>& vertical) {
    if (&control == skip) {
        return;
    }
    if (nodes.contains(&control)) {
        const Rect2 screen = control.global_rect();
        gather_edges(Rect2{(screen.position - area.position) * (1.0F / scale),
                           screen.size * (1.0F / scale)},
                     horizontal, vertical);
    }
    for (const std::unique_ptr<ui::Control>& child : control.children()) {
        collect_candidates(*child, nodes, skip, area, scale, horizontal,
                           vertical);
    }
}

/** Viewport overlay for editing UI controls: the frame, rulers, grid, guides,
 * selection handles and toolbar, with drag, resize, anchor and guide
 * interaction. */
class UiCanvas final : public OverlayContribution {
  public:
    /**
     * @brief Draws the overlay and handles pointer input for one frame.
     * @param context Editor state.
     * @param input Pointer state in the viewport.
     * @return True when the overlay consumes the pointer, so the viewport must
     * not act on it.
     */
    bool update(EditorContext& context, const OverlayInput& input) override;

  private:
    /** Where the interface appears on screen: the panel, the letterboxed area,
     * the reference resolution and the scale between them. */
    struct Geometry {
        Rect2 area{};
        Rect2 panel{};
        Vec2 reference{};
        float scale{1.0F};

        /** @brief Returns the y coordinate of the top ruler, kept inside the
         * panel. */
        [[nodiscard]] float ruler_top() const noexcept {
            return std::max(area.top() - ruler_thickness, panel.top());
        }
        /** @brief Returns the x coordinate of the left ruler, kept inside the
         * panel. */
        [[nodiscard]] float ruler_left() const noexcept {
            return std::max(area.left() - ruler_thickness, panel.left());
        }

        /**
         * @brief Converts a position in reference units to screen pixels.
         * @param value Position in reference units.
         */
        [[nodiscard]] Vec2 to_screen(Vec2 value) const noexcept {
            return area.position + (value * scale);
        }
        /**
         * @brief Converts a screen position to reference units.
         * @param value Position in pixels.
         */
        [[nodiscard]] Vec2 to_reference(Vec2 value) const noexcept {
            return (value - area.position) * (1.0F / scale);
        }
    };

    /** The selected node and the control state needed to draw and drag it, in
     * reference units. */
    struct Selected {
        Guid node{};
        Guid component{};
        ui::Control* control{};
        Rect2 local{};
        Vec2 parent_origin{};
        Vec2 parent_size{};
        ControlLayout layout{};
        bool editable{false};
        bool movable{false};
    };

    /**
     * @brief Splits a rectangle into its four edge positions.
     * @param rect Rectangle converted.
     */
    [[nodiscard]] static Edges rect_edges(const Rect2& rect) noexcept;
    /**
     * @brief Finds where an anchor handle sits: on the parent edge for its
     * side, centred between the other two anchors.
     * @param selected Selected control.
     * @param side Side index.
     * @return The position in reference units.
     */
    [[nodiscard]] static Vec2 anchor_point(const Selected& selected,
                                           std::size_t side) noexcept;
    /**
     * @brief Builds a rectangle from four edge positions.
     * @param edges Left, top, right and bottom positions.
     */
    [[nodiscard]] static Rect2 rect_of_edges(const Edges& edges) noexcept;
    /**
     * @brief Describes the primary selected node for the overlay.
     * @param context Editor state.
     * @param geometry Interface placement on screen.
     * @param scene Scene holding the realized controls.
     * @return The selection; `editable` requires a UI component and `movable`
     * that no container lays the node out.
     */
    [[nodiscard]] static Selected resolve(const EditorContext& context,
                                          const Geometry& geometry,
                                          const Scene& scene);

    /**
     * @brief Draws the interface border, the safe area and, when enabled, the
     * grid.
     * @param context Editor state providing the settings.
     * @param geometry Interface placement on screen.
     * @param list Draw list receiving the shapes.
     */
    void draw_frame(const EditorContext& context, const Geometry& geometry,
                    ImDrawList* list) const;
    /**
     * @brief Draws the top and left rulers with tick marks every 50 reference
     * units.
     * @param geometry Interface placement on screen.
     * @param list Draw list receiving the shapes.
     */
    void draw_rulers(const Geometry& geometry, ImDrawList* list) const;
    /**
     * @brief Draws the saved guides of the open document and the guide being
     * dragged.
     * @param context Editor state providing the saved guides.
     * @param geometry Interface placement on screen.
     * @param list Draw list receiving the lines.
     */
    void draw_guides(const EditorContext& context, const Geometry& geometry,
                     ImDrawList* list) const;
    /**
     * @brief Draws the selection outline, its eight resize handles and its four
     * anchor handles.
     * @param geometry Interface placement on screen.
     * @param selected Selected control; nothing is drawn unless it is editable.
     * @param list Draw list receiving the shapes.
     */
    void draw_selection(const Geometry& geometry, const Selected& selected,
                        ImDrawList* list) const;
    /**
     * @brief Draws the lines of the guides a drag is currently snapped to.
     * @param geometry Interface placement on screen.
     * @param list Draw list receiving the lines.
     */
    void draw_alignment(const Geometry& geometry, ImDrawList* list) const;
    /**
     * @brief Draws the floating toolbar with ruler, grid and snap switches, Add
     * Widget, Preset and Clear Guides, plus a notice for container-laid-out or
     * instanced interfaces.
     * @param context Editor state.
     * @param selected Selected control.
     * @param instance Selected prefab instance, or an empty identifier.
     */
    void draw_toolbar(EditorContext& context, const Selected& selected,
                      Guid instance);

    /**
     * @brief Finds the handle under the pointer, preferring anchors, then edges
     * and corners, then the body.
     * @param geometry Interface placement on screen.
     * @param selected Selected control.
     * @param pointer Pointer position in pixels.
     * @return The handle, or `Handle::None`.
     */
    [[nodiscard]] Handle pick_handle(const Geometry& geometry,
                                     const Selected& selected,
                                     Vec2 pointer) const;
    /**
     * @brief Starts a new guide from a ruler or picks up an existing guide near
     * the pointer, which is removed until dropped.
     * @param context Editor state.
     * @param geometry Interface placement on screen.
     * @param pointer Pointer position in pixels.
     * @return True when a guide drag began.
     */
    [[nodiscard]] bool begin_guide(EditorContext& context,
                                   const Geometry& geometry, Vec2 pointer);
    /**
     * @brief Records the starting state of a control drag.
     * @param selected Control dragged.
     * @param handle Handle grabbed.
     * @param pointer Pointer position in reference units.
     * @param entity Authored entity, kept as the state to restore or undo to.
     */
    void begin_drag(const Selected& selected, Handle handle, Vec2 pointer,
                    const EntityRecord& entity);
    /**
     * @brief Updates the dragged guide or control from the pointer, snapping to
     * guides and the grid, and previews the result in the document.
     * @param context Editor state.
     * @param geometry Interface placement on screen.
     * @param input Pointer state.
     * @param scene Scene holding the realized controls.
     * @param skip Control excluded from snapping candidates.
     */
    void drag(EditorContext& context, const Geometry& geometry,
              const OverlayInput& input, const Scene& scene,
              const ui::Control* skip);
    /**
     * @brief Ends a guide or control drag, committing it as one undo entry or
     * restoring the previous state when cancelled or unmoved.
     * @param context Editor state.
     * @param cancelled True to discard the drag.
     */
    void finish(EditorContext& context, bool cancelled);
    /**
     * @brief Applies a layout preset to the selected control as one undo entry.
     * @param context Editor state.
     * @param selected Selected control; ignored unless editable.
     * @param choice Preset applied, keeping the control's current size.
     */
    void apply_preset(EditorContext& context, const Selected& selected,
                      const PresetChoice& choice);

    Handle dragging_{Handle::None};
    Guid node_{};
    Guid component_{};
    EntityRecord before_{};
    EntityRecord working_{};
    ControlLayout start_{};
    Rect2 start_local_{};
    Vec2 parent_origin_{};
    Vec2 parent_size_{};
    Vec2 grab_{};
    bool consumed_{false};
    bool moved_{false};
    bool snapped_x_{false};
    bool snapped_y_{false};
    float snap_line_x_{};
    float snap_line_y_{};
    bool guide_active_{false};
    bool guide_vertical_{false};
    bool guide_inside_{true};
    float guide_position_{};
    std::string document_;
};

Edges UiCanvas::rect_edges(const Rect2& rect) noexcept {
    return Edges{rect.left(), rect.top(), rect.right(), rect.bottom()};
}

Rect2 UiCanvas::rect_of_edges(const Edges& edges) noexcept {
    return Rect2{Vec2{edges.at(side_left), edges.at(side_top)},
                 Vec2{edges.at(side_right) - edges.at(side_left),
                      edges.at(side_bottom) - edges.at(side_top)}};
}

UiCanvas::Selected UiCanvas::resolve(const EditorContext& context,
                                     const Geometry& geometry,
                                     const Scene& scene) {
    Selected selected;
    const Document* document = context.document();
    if (document == nullptr) {
        return selected;
    }
    const Guid node = document->selection().primary();
    if (!node.valid()) {
        return selected;
    }
    selected.node = node;
    selected.parent_origin = Vec2{};
    selected.parent_size = geometry.reference;

    const ComponentRecord* record =
        ui_component(document->content(), context.components, node);
    if (record == nullptr) {
        return selected;
    }
    selected.editable = true;
    selected.component = record->id;
    selected.layout = layout_of(*record);

    const EntityHandle entity = context.preview.entity_for(node);
    selected.control = entity.valid() ? scene.find_ui_control(entity) : nullptr;
    if (selected.control != nullptr) {
        const float inverse = 1.0F / geometry.scale;
        selected.local = Rect2{selected.control->position() * inverse,
                               selected.control->size() * inverse};
        if (const ui::Control* parent = selected.control->parent();
            parent != nullptr) {
            selected.parent_origin =
                geometry.to_reference(parent->global_position());
            selected.parent_size = parent->size() * inverse;
        }
    } else {
        selected.local = rect_of(selected.layout, selected.parent_size);
    }
    selected.movable = !container_owned(document->content(), node);
    return selected;
}

void UiCanvas::draw_frame(const EditorContext& context,
                          const Geometry& geometry, ImDrawList* list) const {
    const Rect2& area = geometry.area;
    list->AddRect(at(area.position), at(area.end()), palette().border, 0.0F, 0,
                  1.0F);

    const Vec2 inset = geometry.reference * safe_fraction;
    list->AddRect(at(geometry.to_screen(inset)),
                  at(geometry.to_screen(geometry.reference - inset)),
                  faded(palette().border, safe_alpha), 0.0F, 0, 1.0F);

    if (!context.settings.ui_grid || context.settings.ui_grid_step <= 0.0F) {
        return;
    }
    const float step = context.settings.ui_grid_step;
    if (step * geometry.scale < grid_minimum_pixels) {
        return;
    }
    const ImU32 color = faded(palette().border, grid_alpha);
    for (int line = 1; static_cast<float>(line) * step < geometry.reference.x;
         ++line) {
        const float screen =
            geometry.to_screen(Vec2{static_cast<float>(line) * step, 0.0F}).x;
        list->AddLine(ImVec2{screen, area.top()}, ImVec2{screen, area.bottom()},
                      color, 1.0F);
    }
    for (int line = 1; static_cast<float>(line) * step < geometry.reference.y;
         ++line) {
        const float screen =
            geometry.to_screen(Vec2{0.0F, static_cast<float>(line) * step}).y;
        list->AddLine(ImVec2{area.left(), screen}, ImVec2{area.right(), screen},
                      color, 1.0F);
    }
}

void UiCanvas::draw_rulers(const Geometry& geometry, ImDrawList* list) const {
    const Rect2& area = geometry.area;
    const float top = geometry.ruler_top();
    const float left = geometry.ruler_left();
    const ImU32 background = palette().panel_background;
    const ImU32 text = palette().text_secondary;
    list->AddRectFilled(ImVec2{left, top},
                        ImVec2{area.right(), top + ruler_thickness},
                        background);
    list->AddRectFilled(ImVec2{left, top},
                        ImVec2{left + ruler_thickness, area.bottom()},
                        background);

    for (int tick = 0;
         static_cast<float>(tick) * ruler_step <= geometry.reference.x;
         ++tick) {
        const float mark = static_cast<float>(tick) * ruler_step;
        const float screen = geometry.to_screen(Vec2{mark, 0.0F}).x;
        list->AddLine(ImVec2{screen, top + ruler_thickness - ruler_tick},
                      ImVec2{screen, top + ruler_thickness}, text, 1.0F);
        const std::string label = std::to_string(static_cast<int>(mark));
        list->AddText(ImVec2{screen + 2.0F, top}, text, label.c_str());
    }
    for (int tick = 0;
         static_cast<float>(tick) * ruler_step <= geometry.reference.y;
         ++tick) {
        const float mark = static_cast<float>(tick) * ruler_step;
        const float screen = geometry.to_screen(Vec2{0.0F, mark}).y;
        list->AddLine(ImVec2{left + ruler_thickness - ruler_tick, screen},
                      ImVec2{left + ruler_thickness, screen}, text, 1.0F);
        const std::string label = std::to_string(static_cast<int>(mark));
        list->AddText(ImVec2{left, screen + 2.0F}, text, label.c_str());
    }
}

void UiCanvas::draw_guides(const EditorContext& context,
                           const Geometry& geometry, ImDrawList* list) const {
    const ImU32 color = faded(palette().accent, guide_alpha);
    const Rect2& area = geometry.area;
    const auto line = [&](bool vertical, float position) {
        if (vertical) {
            const float screen = geometry.to_screen(Vec2{position, 0.0F}).x;
            list->AddLine(ImVec2{screen, area.top()},
                          ImVec2{screen, area.bottom()}, color, 1.0F);
        } else {
            const float screen = geometry.to_screen(Vec2{0.0F, position}).y;
            list->AddLine(ImVec2{area.left(), screen},
                          ImVec2{area.right(), screen}, color, 1.0F);
        }
    };
    for (const GuideLine& guide : context.project_state.guides) {
        if (guide.document == document_) {
            line(guide.vertical, guide.position);
        }
    }
    if (guide_active_) {
        line(guide_vertical_, guide_position_);
    }
}

void UiCanvas::draw_selection(const Geometry& geometry,
                              const Selected& selected,
                              ImDrawList* list) const {
    if (!selected.editable) {
        return;
    }
    const Rect2 global{selected.parent_origin + selected.local.position,
                       selected.local.size};
    const Vec2 min = geometry.to_screen(global.position);
    const Vec2 max = geometry.to_screen(global.end());
    const ImU32 accent = palette().accent;
    list->AddRect(at(min), at(max), accent, 0.0F, 0, 1.5F);

    const ImU32 fill = selected.movable ? accent : palette().text_disabled;
    const std::array<Vec2, 8> handles{
        Vec2{min.x, min.y}, Vec2{(min.x + max.x) * 0.5F, min.y},
        Vec2{max.x, min.y}, Vec2{max.x, (min.y + max.y) * 0.5F},
        Vec2{max.x, max.y}, Vec2{(min.x + max.x) * 0.5F, max.y},
        Vec2{min.x, max.y}, Vec2{min.x, (min.y + max.y) * 0.5F},
    };
    for (const Vec2 handle : handles) {
        list->AddRectFilled(
            ImVec2{handle.x - handle_extent, handle.y - handle_extent},
            ImVec2{handle.x + handle_extent, handle.y + handle_extent}, fill);
    }

    const ImU32 anchor = palette().warning;
    const std::array<Handle, 4> sides{Handle::AnchorLeft, Handle::AnchorTop,
                                      Handle::AnchorRight,
                                      Handle::AnchorBottom};
    for (const Handle side : sides) {
        const Vec2 position =
            geometry.to_screen(anchor_point(selected, anchor_side(side)));
        list->AddNgonFilled(at(position), anchor_extent, anchor, 4);
    }
}

void UiCanvas::draw_alignment(const Geometry& geometry,
                              ImDrawList* list) const {
    const ImU32 color = palette().warning;
    const Rect2& area = geometry.area;
    if (snapped_x_) {
        const float screen = geometry.to_screen(Vec2{snap_line_x_, 0.0F}).x;
        list->AddLine(ImVec2{screen, area.top()}, ImVec2{screen, area.bottom()},
                      color, 1.0F);
    }
    if (snapped_y_) {
        const float screen = geometry.to_screen(Vec2{0.0F, snap_line_y_}).y;
        list->AddLine(ImVec2{area.left(), screen}, ImVec2{area.right(), screen},
                      color, 1.0F);
    }
}

Vec2 UiCanvas::anchor_point(const Selected& selected,
                            std::size_t side) noexcept {
    const Vec2 origin = selected.parent_origin;
    const Vec2 span = selected.parent_size;
    const ControlLayout& layout = selected.layout;
    const float middle_x =
        (layout.anchors.at(side_left) + layout.anchors.at(side_right)) * 0.5F;
    const float middle_y =
        (layout.anchors.at(side_top) + layout.anchors.at(side_bottom)) * 0.5F;
    if (side == side_left || side == side_right) {
        return Vec2{origin.x + (layout.anchors.at(side) * span.x),
                    origin.y + (middle_y * span.y)};
    }
    return Vec2{origin.x + (middle_x * span.x),
                origin.y + (layout.anchors.at(side) * span.y)};
}

Handle UiCanvas::pick_handle(const Geometry& geometry, const Selected& selected,
                             Vec2 pointer) const {
    if (!selected.editable) {
        return Handle::None;
    }
    const std::array<Handle, 4> anchors{Handle::AnchorLeft, Handle::AnchorTop,
                                        Handle::AnchorRight,
                                        Handle::AnchorBottom};
    for (const Handle handle : anchors) {
        if (near_point(pointer, geometry.to_screen(anchor_point(
                                    selected, anchor_side(handle))))) {
            return handle;
        }
    }
    const Rect2 global{selected.parent_origin + selected.local.position,
                       selected.local.size};
    const Vec2 min = geometry.to_screen(global.position);
    const Vec2 max = geometry.to_screen(global.end());
    const Vec2 mid{(min.x + max.x) * 0.5F, (min.y + max.y) * 0.5F};
    const std::array<std::pair<Vec2, Handle>, 8> corners{
        std::pair{Vec2{min.x, min.y}, Handle::TopLeft},
        std::pair{Vec2{mid.x, min.y}, Handle::Top},
        std::pair{Vec2{max.x, min.y}, Handle::TopRight},
        std::pair{Vec2{max.x, mid.y}, Handle::Right},
        std::pair{Vec2{max.x, max.y}, Handle::BottomRight},
        std::pair{Vec2{mid.x, max.y}, Handle::Bottom},
        std::pair{Vec2{min.x, max.y}, Handle::BottomLeft},
        std::pair{Vec2{min.x, mid.y}, Handle::Left},
    };
    for (const auto& [position, handle] : corners) {
        if (near_point(pointer, position)) {
            return handle;
        }
    }
    return Rect2{min, max - min}.contains(pointer) ? Handle::Body
                                                   : Handle::None;
}

bool UiCanvas::begin_guide(EditorContext& context, const Geometry& geometry,
                           Vec2 pointer) {
    const Rect2& area = geometry.area;
    const float top = geometry.ruler_top();
    const float left = geometry.ruler_left();
    const bool in_top = pointer.y >= top && pointer.y < top + ruler_thickness &&
                        pointer.x >= left && pointer.x <= area.right();
    const bool in_left = pointer.x >= left &&
                         pointer.x < left + ruler_thickness &&
                         pointer.y >= top && pointer.y <= area.bottom();
    if (context.settings.ui_rulers && (in_top || in_left)) {
        const Vec2 reference = geometry.to_reference(pointer);
        guide_active_ = true;
        guide_vertical_ = in_left;
        guide_position_ = in_left ? reference.x : reference.y;
        guide_inside_ = true;
        return true;
    }
    if (!area.contains(pointer)) {
        return false;
    }
    std::vector<GuideLine>& guides = context.project_state.guides;
    for (std::size_t index = 0; index < guides.size(); ++index) {
        const GuideLine& guide = guides.at(index);
        if (guide.document != document_) {
            continue;
        }
        const Vec2 screen =
            geometry.to_screen(guide.vertical ? Vec2{guide.position, 0.0F}
                                              : Vec2{0.0F, guide.position});
        const float distance = guide.vertical ? std::fabs(pointer.x - screen.x)
                                              : std::fabs(pointer.y - screen.y);
        if (distance > grab_pixels) {
            continue;
        }
        guide_active_ = true;
        guide_vertical_ = guide.vertical;
        guide_position_ = guide.position;
        guide_inside_ = true;
        guides.erase(guides.begin() + static_cast<std::ptrdiff_t>(index));
        return true;
    }
    return false;
}

void UiCanvas::begin_drag(const Selected& selected, Handle handle, Vec2 pointer,
                          const EntityRecord& entity) {
    dragging_ = handle;
    node_ = selected.node;
    component_ = selected.component;
    before_ = entity;
    working_ = entity;
    start_ = selected.layout;
    start_local_ = selected.local;
    parent_origin_ = selected.parent_origin;
    parent_size_ = selected.parent_size;
    grab_ = pointer;
    moved_ = false;
}

void UiCanvas::drag(EditorContext& context, const Geometry& geometry,
                    const OverlayInput& input, const Scene& scene,
                    const ui::Control* skip) {
    snapped_x_ = false;
    snapped_y_ = false;
    const Vec2 pointer = geometry.to_reference(input.pointer);
    if (guide_active_) {
        guide_position_ = guide_vertical_ ? pointer.x : pointer.y;
        guide_inside_ = geometry.area.contains(input.pointer);
        return;
    }
    Document* document = context.document();
    if (document == nullptr || dragging_ == Handle::None) {
        return;
    }
    if (!moved_) {
        const Vec2 travel = (pointer - grab_) * geometry.scale;
        if (std::fabs(travel.x) < drag_threshold_pixels &&
            std::fabs(travel.y) < drag_threshold_pixels) {
            return;
        }
        moved_ = true;
    }

    ControlLayout next = start_;
    if (is_anchor(dragging_)) {
        const std::size_t side = anchor_side(dragging_);
        const bool horizontal = side == side_left || side == side_right;
        const float span = horizontal ? parent_size_.x : parent_size_.y;
        const float origin = horizontal ? parent_origin_.x : parent_origin_.y;
        const float position = horizontal ? pointer.x : pointer.y;
        const float value = span <= 0.0F ? 0.0F : (position - origin) / span;
        next = anchor_dragged(start_, static_cast<ui::Side>(side), value,
                              parent_size_);
    } else {
        SnapSettings settings;
        settings.grid = context.settings.ui_grid;
        settings.step = context.settings.ui_grid_step;
        settings.guides = context.settings.ui_snap;
        settings.threshold = snap_pixels / geometry.scale;

        std::vector<float> horizontal;
        std::vector<float> vertical;
        if (settings.guides) {
            collect_candidates(
                scene.ui().root(), control_nodes(scene, context.preview), skip,
                geometry.area, geometry.scale, horizontal, vertical);
            const Vec2 inset = geometry.reference * safe_fraction;
            gather_edges(Rect2{Vec2{}, geometry.reference}, horizontal,
                         vertical);
            gather_edges(Rect2{inset, geometry.reference - (inset * 2.0F)},
                         horizontal, vertical);
            for (const GuideLine& guide : context.project_state.guides) {
                if (guide.document != document_) {
                    continue;
                }
                (guide.vertical ? horizontal : vertical)
                    .push_back(guide.position);
            }
        }

        const Edges start = rect_edges(
            Rect2{parent_origin_ + start_local_.position, start_local_.size});
        Vec2 delta = pointer - grab_;
        const bool body = dragging_ == Handle::Body;
        const bool left = body || moves_left(dragging_);
        const bool right = body || moves_right(dragging_);
        const bool top = body || moves_top(dragging_);
        const bool bottom = body || moves_bottom(dragging_);

        std::vector<float> moving_x;
        std::vector<float> moving_y;
        if (left) {
            moving_x.push_back(start.at(side_left) + delta.x);
        }
        if (right) {
            moving_x.push_back(start.at(side_right) + delta.x);
        }
        if (body) {
            moving_x.push_back(
                ((start.at(side_left) + start.at(side_right)) * 0.5F) +
                delta.x);
        }
        if (top) {
            moving_y.push_back(start.at(side_top) + delta.y);
        }
        if (bottom) {
            moving_y.push_back(start.at(side_bottom) + delta.y);
        }
        if (body) {
            moving_y.push_back(
                ((start.at(side_top) + start.at(side_bottom)) * 0.5F) +
                delta.y);
        }

        const SnapResult snap_x =
            snap_axis(SnapInput{moving_x, horizontal}, settings);
        const SnapResult snap_y =
            snap_axis(SnapInput{moving_y, vertical}, settings);
        delta.x += snap_x.delta;
        delta.y += snap_y.delta;
        snapped_x_ = snap_x.guided;
        snapped_y_ = snap_y.guided;
        snap_line_x_ = snap_x.line;
        snap_line_y_ = snap_y.line;

        if (!body) {
            const float width = start.at(side_right) - start.at(side_left);
            const float height = start.at(side_bottom) - start.at(side_top);
            if (moves_left(dragging_)) {
                delta.x = std::min(delta.x, width - minimum_extent);
            } else if (moves_right(dragging_)) {
                delta.x = std::max(delta.x, minimum_extent - width);
            }
            if (moves_top(dragging_)) {
                delta.y = std::min(delta.y, height - minimum_extent);
            } else if (moves_bottom(dragging_)) {
                delta.y = std::max(delta.y, minimum_extent - height);
            }
        }
        next =
            offset_dragged(start_, OffsetDrag{delta, left, top, right, bottom});
    }

    for (ComponentRecord& record : working_.components) {
        if (record.id == component_) {
            write_layout(record, next);
        }
    }
    document->preview_entity(node_, working_);
}

void UiCanvas::finish(EditorContext& context, bool cancelled) {
    if (guide_active_) {
        if (!cancelled && guide_inside_) {
            context.project_state.guides.push_back(
                GuideLine{document_, guide_vertical_, guide_position_});
        }
        guide_active_ = false;
    }
    if (dragging_ == Handle::None) {
        return;
    }
    const Handle handle = dragging_;
    const bool moved = moved_;
    dragging_ = Handle::None;
    moved_ = false;
    snapped_x_ = false;
    snapped_y_ = false;

    Document* document = context.document();
    if (document == nullptr || !node_.valid()) {
        return;
    }
    if (cancelled || !moved || working_ == before_) {
        document->preview_entity(node_, before_);
        return;
    }
    const char* name = "Move Control";
    if (is_anchor(handle)) {
        name = "Anchor Control";
    } else if (handle != Handle::Body) {
        name = "Resize Control";
    }
    document->apply(std::make_unique<SetEntityCommand>(before_, working_, name,
                                                       DocumentChange::Node));
}

void UiCanvas::apply_preset(EditorContext& context, const Selected& selected,
                            const PresetChoice& choice) {
    Document* document = context.document();
    if (document == nullptr || !selected.editable) {
        return;
    }
    const EntityRecord* record =
        find_entity(document->content(), selected.node);
    if (record == nullptr) {
        return;
    }
    EntityRecord after = *record;
    const ControlLayout layout =
        preset_layout(choice.preset, selected.local.size);
    for (ComponentRecord& component : after.components) {
        if (component.id == selected.component) {
            write_layout(component, layout, choice.key);
        }
    }
    if (after == *record) {
        return;
    }
    document->apply(std::make_unique<SetEntityCommand>(
        *record, std::move(after), "Layout Preset", DocumentChange::Node));
}

void UiCanvas::draw_toolbar(EditorContext& context, const Selected& selected,
                            Guid instance) {
    const ViewportView& view = context.viewport.view();
    const ImGuiWindowFlags flags =
        ImGuiWindowFlags_NoDecoration | ImGuiWindowFlags_NoDocking |
        ImGuiWindowFlags_AlwaysAutoResize | ImGuiWindowFlags_NoSavedSettings |
        ImGuiWindowFlags_NoFocusOnAppearing | ImGuiWindowFlags_NoNav |
        ImGuiWindowFlags_NoMove;
    const float pad = overlay_margin * ImGui::GetFontSize();
    ImGui::SetNextWindowPos(ImVec2{view.input_min.x + view.input_size.x - pad,
                                   view.input_min.y + view.input_size.y - pad},
                            ImGuiCond_Always, ImVec2{1.0F, 1.0F});
    ImGui::SetNextWindowBgAlpha(overlay_alpha);
    if (!ImGui::Begin("##ui_canvas", nullptr, flags)) {
        ImGui::End();
        return;
    }

    if (instance.valid()) {
        ImGui::TextUnformatted("Instanced interface: open it to edit");
        const PrefabInstanceRecord* record =
            find_instance(context.document()->content(), instance);
        const std::string path =
            record == nullptr ? std::string{} : record->prefab.last_known_path;
        if (ImGui::Button("Open Interface") && !path.empty()) {
            context.actions.request(EditorAction::OpenDocument, path);
        }
        ImGui::Separator();
    }

    ImGui::Checkbox("Rulers", &context.settings.ui_rulers);
    ImGui::SameLine();
    ImGui::Checkbox("Grid", &context.settings.ui_grid);
    ImGui::SameLine();
    ImGui::SetNextItemWidth(ImGui::GetFontSize() * 4.0F);
    ImGui::DragFloat("##step", &context.settings.ui_grid_step, 1.0F, 1.0F,
                     512.0F, "%.0f");
    ImGui::SameLine();
    ImGui::Checkbox("Snap", &context.settings.ui_snap);

    if (ImGui::Button("Add Widget")) {
        ImGui::OpenPopup("ui_widgets");
    }
    if (ImGui::BeginPopup("ui_widgets")) {
        for (const CreateEntry& entry : create_entries(context.components)) {
            if (entry.category != component_categories::user_interface) {
                continue;
            }
            if (ImGui::MenuItem(entry.label.c_str())) {
                context.actions.request(EditorAction::AddEntity, entry.type);
            }
        }
        ImGui::EndPopup();
    }
    ImGui::SameLine();
    ImGui::BeginDisabled(!selected.editable);
    if (ImGui::Button("Preset")) {
        ImGui::OpenPopup("ui_presets");
    }
    ImGui::EndDisabled();
    if (ImGui::BeginPopup("ui_presets")) {
        for (const PresetChoice& choice : preset_choices()) {
            if (ImGui::MenuItem(std::string{choice.label}.c_str())) {
                apply_preset(context, selected, choice);
            }
        }
        ImGui::EndPopup();
    }
    ImGui::SameLine();
    const bool any_guide = std::ranges::any_of(
        context.project_state.guides,
        [this](const GuideLine& guide) { return guide.document == document_; });
    ImGui::BeginDisabled(!any_guide);
    if (ImGui::Button("Clear Guides")) {
        std::erase_if(context.project_state.guides,
                      [this](const GuideLine& guide) {
                          return guide.document == document_;
                      });
    }
    ImGui::EndDisabled();

    if (selected.editable && !selected.movable) {
        ImGui::TextDisabled(
            "Laid out by its container: set the container's properties");
    }
    ImGui::End();
}

bool UiCanvas::update(EditorContext& context, const OverlayInput& input) {
    Document* document = context.document();
    if (document == nullptr || context.scene == nullptr) {
        finish(context, true);
        return false;
    }
    const EntityDocument& content = document->content();
    const bool authors_interface = std::ranges::any_of(
        content.entities, [&context](const EntityRecord& entity) {
            return std::ranges::any_of(
                entity.components, [&context](const ComponentRecord& record) {
                    return is_ui_component(context.components, record.type);
                });
        });

    Guid instance{};
    const Guid primary = document->selection().primary();
    if (primary.valid() && find_instance(content, primary) != nullptr) {
        instance = primary;
    }
    if (!authors_interface && !instance.valid()) {
        finish(context, true);
        return false;
    }

    Scene& scene = *context.scene;
    const ViewportView& view = context.viewport.view();
    Geometry geometry;
    geometry.reference =
        Vec2{static_cast<float>(context.project.viewport_width),
             static_cast<float>(context.project.viewport_height)};
    if (geometry.reference.x <= 0.0F || geometry.reference.y <= 0.0F ||
        view.input_size.x <= 0.0F) {
        finish(context, true);
        return false;
    }
    geometry.panel = Rect2{Vec2{view.input_min.x, view.input_min.y},
                           Vec2{view.input_size.x, view.input_size.y}};
    geometry.area = letterboxed_rect(geometry.panel.position,
                                     geometry.panel.size, geometry.reference);
    geometry.scale = geometry.area.size.x / geometry.reference.x;
    document_ = document->path().generic_string();

    const Selected selected = resolve(context, geometry, scene);
    if (!authors_interface) {
        draw_toolbar(context, selected, instance);
        return false;
    }

    ImDrawList* list = ImGui::GetWindowDrawList();
    list->PushClipRect(view.input_min,
                       ImVec2{view.input_min.x + view.input_size.x,
                              view.input_min.y + view.input_size.y},
                       true);
    draw_frame(context, geometry, list);
    if (context.settings.ui_rulers) {
        draw_rulers(geometry, list);
    }
    draw_guides(context, geometry, list);
    draw_selection(geometry, selected, list);
    draw_alignment(geometry, list);
    list->PopClipRect();

    draw_toolbar(context, selected, instance);

    if (dragging_ != Handle::None || guide_active_) {
        if (input.cancel) {
            finish(context, true);
        } else if (input.down) {
            drag(context, geometry, input, scene, selected.control);
        } else {
            finish(context, false);
        }
        return true;
    }

    Handle handle = Handle::None;
    if (input.hovered) {
        handle = pick_handle(geometry, selected, input.pointer);
        if (handle != Handle::None && handle != Handle::Body) {
            ImGui::SetMouseCursor(cursor_for(handle));
        }
    }

    const std::unordered_map<const ui::Control*, Guid> nodes =
        control_nodes(scene, context.preview);
    Hit hit;
    if (input.hovered && geometry.area.contains(input.pointer)) {
        hit_test(scene.ui().root(), input.pointer, nodes, hit);
    }
    ui::Control* under = hit.control;

    if (input.pressed) {
        if (begin_guide(context, geometry, input.pointer)) {
            consumed_ = true;
            return true;
        }
        PointerTarget target;
        target.movable = selected.movable;
        target.on_handle = handle != Handle::None;
        target.on_edge = target.on_handle && handle != Handle::Body;
        target.over_descendant = under != nullptr &&
                                 selected.control != nullptr &&
                                 under != selected.control &&
                                 selected.control->is_ancestor_of(*under);
        if (begins_drag(target)) {
            if (const EntityRecord* record =
                    find_entity(content, selected.node);
                record != nullptr) {
                begin_drag(selected, handle,
                           geometry.to_reference(input.pointer), *record);
                consumed_ = true;
                return true;
            }
        }
        if (under != nullptr) {
            const Guid node = nodes.at(under);
            if (input.control) {
                document->selection().toggle(node);
            } else {
                document->selection().set(node);
            }
            consumed_ = true;
            return true;
        }
    }
    if (consumed_) {
        consumed_ = input.down;
        return true;
    }
    return handle != Handle::None || under != nullptr;
}

} // namespace

std::unique_ptr<OverlayContribution> make_ui_canvas() {
    return std::make_unique<UiCanvas>();
}

} // namespace voxel::editor
