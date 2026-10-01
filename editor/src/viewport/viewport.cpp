#include "viewport/viewport.hpp"

#include "app/authoring.hpp"
#include "app/console_log.hpp"
#include "app/editor_context.hpp"
#include "app/settings.hpp"
#include "app/subsystem.hpp"
#include "app/theme.hpp"
#include "run/game_launcher.hpp"
#include "viewport/game_view.hpp"
#include "viewport/gizmo_draw.hpp"
#include "viewport/picking.hpp"

#include <algorithm>
#include <array>
#include <cstddef>
#include <cstdint>
#include <imgui_internal.h>
#include <string>
#include <vector>

namespace voxel::editor {
namespace {

constexpr float grid_extent = 20.0F;
constexpr float grid_spacing = 0.5F;
constexpr float toolbar_spacing = 4.0F;
constexpr float overlay_margin = 0.6F;
constexpr float overlay_alpha = 0.85F;
constexpr float overlay_button_width = 4.4F;
constexpr float axis_radius = 2.2F;
constexpr float axis_label_offset = 0.35F;
constexpr float origin_focus_extent = 1.0F;
constexpr std::array<ImGuiKey, 3> constrain_keys{ImGuiKey_X, ImGuiKey_Y,
                                                 ImGuiKey_Z};

/**
 * @brief Replaces the alpha channel of a packed color.
 * @param color Packed color.
 * @param alpha New alpha in 0 through 255.
 */
[[nodiscard]] ImU32 faded(ImU32 color, int alpha) noexcept {
    return (color & 0x00FFFFFFU) |
           (static_cast<ImU32>(alpha) << IM_COL32_A_SHIFT);
}

/**
 * @brief Converts a pointer position to normalized device coordinates of the
 * view image.
 * @param pointer Pointer position in pixels.
 * @param view Viewport rectangles.
 */
[[nodiscard]] Vec2 to_ndc(ImVec2 pointer, const ViewportView& view) noexcept {
    const float x = ((pointer.x - view.image_min.x) / view.image_size.x);
    const float y = ((pointer.y - view.image_min.y) / view.image_size.y);
    return Vec2{(x * 2.0F) - 1.0F, 1.0F - (y * 2.0F)};
}

/**
 * @brief Collects the active popups and tooltips that overlap the game surface.
 * @param game Surface of the game.
 * @return Rectangles in screen pixels, clipped to the surface.
 */
[[nodiscard]] std::vector<WindowRect> popup_cutouts(const GameSurface& game) {
    std::vector<WindowRect> cutouts;
    const ImGuiContext* context = ImGui::GetCurrentContext();
    if (context == nullptr || game.size.x < 1.0F) {
        return cutouts;
    }
    const float game_max_x = game.min.x + game.size.x;
    const float game_max_y = game.min.y + game.size.y;
    constexpr auto popup_flags = static_cast<ImGuiWindowFlags>(
        static_cast<int>(ImGuiWindowFlags_Popup) |
        static_cast<int>(ImGuiWindowFlags_Tooltip));
    for (const ImGuiWindow* window : context->Windows) {
        if (window == nullptr || !window->WasActive || window->Hidden) {
            continue;
        }
        if ((window->Flags & popup_flags) == 0) {
            continue;
        }
        const float min_x = std::max(window->Pos.x, game.min.x);
        const float min_y = std::max(window->Pos.y, game.min.y);
        const float max_x =
            std::min(window->Pos.x + window->Size.x, game_max_x);
        const float max_y =
            std::min(window->Pos.y + window->Size.y, game_max_y);
        if (max_x <= min_x || max_y <= min_y) {
            continue;
        }
        cutouts.push_back(WindowRect{
            static_cast<int>(min_x), static_cast<int>(min_y),
            static_cast<int>(max_x - min_x), static_cast<int>(max_y - min_y)});
    }
    return cutouts;
}

/**
 * @brief Paints the window background around a rectangle on the background draw
 * list, hiding the scene outside it.
 * @param hole_min Top-left of the visible hole.
 * @param hole_size Size of the hole.
 */
void mask_around(ImVec2 hole_min, ImVec2 hole_size) {
    const ImGuiViewport* main = ImGui::GetMainViewport();
    const ImVec2 top_left = main->Pos;
    const ImVec2 bottom_right{main->Pos.x + main->Size.x,
                              main->Pos.y + main->Size.y};
    const ImVec2 min{std::clamp(hole_min.x, top_left.x, bottom_right.x),
                     std::clamp(hole_min.y, top_left.y, bottom_right.y)};
    const ImVec2 max{
        std::clamp(hole_min.x + hole_size.x, min.x, bottom_right.x),
        std::clamp(hole_min.y + hole_size.y, min.y, bottom_right.y)};
    const ImU32 color = palette().window_background;
    ImDrawList* list = ImGui::GetBackgroundDrawList();
    list->AddRectFilled(top_left, ImVec2{bottom_right.x, min.y}, color);
    list->AddRectFilled(ImVec2{top_left.x, max.y}, bottom_right, color);
    list->AddRectFilled(ImVec2{top_left.x, min.y}, ImVec2{min.x, max.y}, color);
    list->AddRectFilled(ImVec2{max.x, min.y}, ImVec2{bottom_right.x, max.y},
                        color);
}

/**
 * @brief Draws the X, Y and Z axis gizmo, back to front.
 * @param list Draw list to add to.
 * @param camera Camera whose orientation is shown.
 * @param centre Centre of the indicator in pixels.
 * @param radius Length of an axis in pixels.
 */
void draw_axis_indicator(ImDrawList* list, const Camera& camera, ImVec2 centre,
                         float radius) {
    const std::array<Vec3, 3> axes{
        Vec3{1.0F, 0.0F, 0.0F}, Vec3{0.0F, 1.0F, 0.0F}, Vec3{0.0F, 0.0F, 1.0F}};
    const std::array<ImU32, 3> colors{palette().axis_x, palette().axis_y,
                                      palette().axis_z};
    const std::array<const char*, 3> names{"X", "Y", "Z"};
    const Vec3 right = camera.right();
    const Vec3 up = camera.up();
    const Vec3 forward = camera.forward();

    std::array<int, 3> order{0, 1, 2};
    const auto depth = [&](int axis) {
        return dot(axes[static_cast<std::size_t>(axis)], forward);
    };
    std::ranges::sort(order, [&](int a, int b) { return depth(a) > depth(b); });

    for (const int index : order) {
        const auto slot = static_cast<std::size_t>(index);
        const Vec3 axis = axes[slot];
        const ImVec2 tip{centre.x + (dot(axis, right) * radius),
                         centre.y - (dot(axis, up) * radius)};
        const ImU32 color = colors[slot];
        list->AddLine(centre, tip, color, 1.5F);
        list->AddCircleFilled(tip, radius * axis_label_offset, color);
        const ImVec2 text = ImGui::CalcTextSize(names[slot]);
        list->AddText(ImVec2{tip.x - (text.x * 0.5F), tip.y - (text.y * 0.5F)},
                      palette().text, names[slot]);
    }
}

/**
 * @brief Draws a button that is highlighted while selected.
 * @param label Button label.
 * @param selected Whether to highlight it.
 * @param width Button width, or 0 for automatic.
 * @return True when pressed.
 */
bool tool_button(const char* label, bool selected, float width = 0.0F) {
    ImGui::PushStyleColor(
        ImGuiCol_Button,
        to_vec4(selected ? palette().input_active : palette().input_field));
    const bool pressed = ImGui::Button(label, ImVec2{width, 0.0F});
    ImGui::PopStyleColor();
    return pressed;
}

} // namespace

void Viewport::set_camera(CameraHandle camera) noexcept {
    camera_ = camera;
}

CameraHandle Viewport::camera() const noexcept {
    return camera_;
}

EditorCamera& Viewport::control() noexcept {
    return control_;
}

CentreView Viewport::centre() const noexcept {
    return centre_;
}

void Viewport::set_centre(CentreView centre) noexcept {
    if (centre_ != centre) {
        pending_centre_ = centre;
    }
    centre_ = centre;
    gizmo_.cancel();
}

GizmoMode Viewport::mode() const noexcept {
    return mode_;
}

void Viewport::set_mode(GizmoMode mode) noexcept {
    mode_ = mode;
    gizmo_.cancel();
}

GizmoSpace Viewport::space() const noexcept {
    return space_;
}

void Viewport::toggle_space() noexcept {
    space_ =
        space_ == GizmoSpace::World ? GizmoSpace::Local : GizmoSpace::World;
}

const ViewportView& Viewport::view() const noexcept {
    return view_;
}

const GameSurface& Viewport::game_surface() const noexcept {
    return game_surface_;
}

std::span<const WindowRect> Viewport::game_cutouts() const noexcept {
    return game_cutouts_;
}

GameViewSettings& Viewport::game_settings() noexcept {
    return game_;
}

bool Viewport::navigating() const noexcept {
    return navigating_;
}

void Viewport::focus_selection(EditorContext& context) {
    const Document* document = context.document();
    if (document == nullptr) {
        return;
    }
    const Guid node = document->selection().primary();
    const std::optional<Aabb> bounds =
        node.valid() ? context.preview.node_bounds(*document, node)
                     : context.preview.document_bounds(*document);
    if (bounds.has_value()) {
        control_.frame(*bounds);
    }
}

void Viewport::focus_origin() {
    control_.frame(Aabb{
        Vec3{-origin_focus_extent, -origin_focus_extent, -origin_focus_extent},
        Vec3{origin_focus_extent, origin_focus_extent, origin_focus_extent}});
}

void Viewport::draw_view_tabs() {
    if (!ImGui::BeginTabBar("centre_views", ImGuiTabBarFlags_None)) {
        return;
    }
    const auto tab = [this](const char* label, CentreView view) {
        ImGuiTabItemFlags flags = ImGuiTabItemFlags_None;
        if (pending_centre_.has_value() && *pending_centre_ == view) {
            flags = ImGuiTabItemFlags_SetSelected;
        }
        if (ImGui::BeginTabItem(label, nullptr, flags)) {
            if (centre_ != view) {
                centre_ = view;
                gizmo_.cancel();
            }
            ImGui::EndTabItem();
        }
    };
    tab("Scene", CentreView::Scene);
    tab("Game", CentreView::Game);
    pending_centre_.reset();
    ImGui::EndTabBar();
}

void Viewport::draw_scene_overlays(EditorContext& context) {
    const ImGuiWindowFlags flags =
        ImGuiWindowFlags_NoDecoration | ImGuiWindowFlags_NoDocking |
        ImGuiWindowFlags_AlwaysAutoResize | ImGuiWindowFlags_NoSavedSettings |
        ImGuiWindowFlags_NoFocusOnAppearing | ImGuiWindowFlags_NoNav |
        ImGuiWindowFlags_NoMove;
    const float pad = overlay_margin * ImGui::GetFontSize();

    ImGui::SetNextWindowPos(
        ImVec2{view_.input_min.x + pad, view_.input_min.y + pad});
    ImGui::SetNextWindowBgAlpha(overlay_alpha);
    if (ImGui::Begin("##viewport_tools", nullptr, flags)) {
        const float width = ImGui::GetFontSize() * overlay_button_width;
        if (tool_button("Select", mode_ == GizmoMode::Select, width)) {
            context.actions.request(EditorAction::ToolSelect);
        }
        if (tool_button("Move", mode_ == GizmoMode::Move, width)) {
            context.actions.request(EditorAction::ToolMove);
        }
        if (tool_button("Rotate", mode_ == GizmoMode::Rotate, width)) {
            context.actions.request(EditorAction::ToolRotate);
        }
        ImGui::Separator();
        if (tool_button(space_ == GizmoSpace::Local ? "Local" : "World", false,
                        width)) {
            context.actions.request(EditorAction::ToggleLocalSpace);
        }
    }
    ImGui::End();

    ImGui::SetNextWindowPos(
        ImVec2{view_.input_min.x + pad,
               view_.input_min.y + view_.input_size.y - pad},
        ImGuiCond_Always, ImVec2{0.0F, 1.0F});
    ImGui::SetNextWindowBgAlpha(overlay_alpha);
    if (ImGui::Begin("##viewport_display", nullptr, flags)) {
        ImGui::Checkbox("Grid", &context.settings.show_grid);
        ImGui::SameLine(0.0F, toolbar_spacing * 2.0F);
        ImGui::Checkbox("Gizmos", &context.settings.show_gizmos);
        ImGui::SameLine(0.0F, toolbar_spacing * 2.0F);
        ImGui::Checkbox("Lighting", &context.settings.scene_lighting);
        const Preview& preview = context.preview;
        if (!preview.error().empty()) {
            ImGui::SameLine(0.0F, toolbar_spacing * 3.0F);
            ImGui::PushStyleColor(ImGuiCol_Text, to_vec4(palette().error));
            ImGui::TextUnformatted(preview.error().c_str());
            ImGui::PopStyleColor();
        }
    }
    ImGui::End();
}

void Viewport::draw_overlay(EditorContext& context,
                            const Camera& scene_camera) const {
    const Document* document = context.document();
    ImDrawList* list = ImGui::GetWindowDrawList();
    list->PushClipRect(view_.input_min,
                       ImVec2{view_.input_min.x + view_.input_size.x,
                              view_.input_min.y + view_.input_size.y},
                       true);
    const GizmoDraw draw{
        list, scene_camera,
        GizmoView{view_.image_min, view_.image_size, view_.aspect}};

    draw_axis_indicator(
        list, scene_camera,
        ImVec2{view_.input_min.x + view_.input_size.x -
                   (axis_radius * ImGui::GetFontSize()),
               view_.input_min.y + (axis_radius * ImGui::GetFontSize())},
        (axis_radius - axis_label_offset) * ImGui::GetFontSize() * 0.5F);

    if (context.settings.show_grid) {
        draw.grid(GizmoGrid{grid_extent, grid_spacing,
                            faded(palette().border, 90),
                            faded(palette().border, 170)});
        draw.line(GizmoSegment{Vec3{-grid_extent, 0.0F, 0.0F},
                               Vec3{grid_extent, 0.0F, 0.0F}},
                  GizmoStroke{faded(palette().axis_x, 160), 1.0F});
        draw.line(GizmoSegment{Vec3{0.0F, 0.0F, -grid_extent},
                               Vec3{0.0F, 0.0F, grid_extent}},
                  GizmoStroke{faded(palette().axis_z, 160), 1.0F});
    }

    if (document != nullptr && context.settings.show_gizmos) {
        const EntityDocument& content = document->content();
        for (const NodeRef& node : node_order(content)) {
            const bool selected = document->selection().contains(node.id);
            if (const EntityRecord* entity = find_entity(content, node.id)) {
                for (const ComponentRecord& component : entity->components) {
                    context.subsystems.draw_gizmos(draw, context, node.id,
                                                   component, selected);
                }
            }
            if (!selected) {
                continue;
            }
            const Aabb local = node_local_bounds(
                context.components, context.assets, content, node.id);
            draw.box(node_global_transform(content, node.id), local,
                     GizmoStroke{palette().accent, 1.0F});
        }
    }
    list->PopClipRect();
}

void Viewport::draw(EditorContext& context, Scene& scene,
                    const FrameInfo& frame, const DockArea& area) {
    const float aspect = frame.aspect_ratio;
    const ImGuiViewport* main = ImGui::GetMainViewport();
    view_.image_min = main->Pos;
    view_.image_size = main->Size;
    view_.aspect = aspect;

    const bool opaque = centre_ == CentreView::Game;
    ImGuiWindowFlags flags =
        ImGuiWindowFlags_NoDecoration | ImGuiWindowFlags_NoDocking |
        ImGuiWindowFlags_NoSavedSettings | ImGuiWindowFlags_NoScrollWithMouse |
        ImGuiWindowFlags_NoBringToFrontOnFocus | ImGuiWindowFlags_NoNavFocus;
    if (!opaque) {
        flags |= ImGuiWindowFlags_NoBackground;
    }
    ImGui::SetNextWindowPos(area.min);
    ImGui::SetNextWindowSize(area.size);
    ImGui::SetNextWindowBgAlpha(opaque ? 1.0F : 0.0F);
    ImGui::PushStyleColor(ImGuiCol_WindowBg,
                          to_vec4(palette().viewport_surround));
    const bool open = ImGui::Begin("Viewport", nullptr, flags);
    ImGui::PopStyleColor();
    if (!open) {
        ImGui::End();
        return;
    }

    draw_view_tabs();
    if (centre_ == CentreView::Game) {
        draw_game_toolbar(context, game_, game_surface_);
    }

    const ImVec2 surface = ImGui::GetContentRegionAvail();
    view_.input_min = ImGui::GetCursorScreenPos();
    view_.input_size =
        ImVec2{std::max(surface.x, 1.0F), std::max(surface.y, 1.0F)};
    ImGui::InvisibleButton("surface", view_.input_size,
                           ImGuiButtonFlags_MouseButtonLeft |
                               ImGuiButtonFlags_MouseButtonRight |
                               ImGuiButtonFlags_MouseButtonMiddle);
    hovered_ = ImGui::IsItemHovered();

    if (centre_ != CentreView::Game) {
        draw_scene_overlays(context);
    }

    if (centre_ == CentreView::Game) {
        navigating_ = false;
        mask_around(ImVec2{}, ImVec2{});
        game_surface_ =
            draw_game_view(context, game_, view_.input_min, view_.input_size);
        game_cutouts_ = popup_cutouts(game_surface_);
        ImGui::End();
        return;
    }
    game_surface_ = GameSurface{};
    game_cutouts_.clear();
    mask_around(view_.input_min, view_.input_size);

    const ImGuiIO& io = ImGui::GetIO();
    CameraInput navigation{};
    navigation.delta_seconds = frame.delta_seconds;
    const bool alt = io.KeyAlt;
    const bool shift = io.KeyShift;
    const bool ctrl = io.KeyCtrl;
    const bool right_down = ImGui::IsMouseDown(ImGuiMouseButton_Right);
    const bool middle_down = ImGui::IsMouseDown(ImGuiMouseButton_Middle);
    const bool left_down = ImGui::IsMouseDown(ImGuiMouseButton_Left);
    const bool dragging_in_view =
        hovered_ || ImGui::IsItemActive() || navigating_;

    navigating_ = false;
    if (dragging_in_view) {
        if (right_down) {
            navigation.look = true;
            navigation.fly = true;
        } else if (middle_down) {
            if (shift) {
                navigation.pan = true;
            } else if (ctrl) {
                navigation.zoom_drag = true;
            } else {
                navigation.orbit = true;
            }
        }
        navigating_ = navigation.pan || navigation.orbit || navigation.look ||
                      navigation.zoom_drag;
        navigation.pointer_delta = Vec2{io.MouseDelta.x, io.MouseDelta.y};
        if (hovered_) {
            navigation.wheel = io.MouseWheel;
        }
        if (navigation.fly) {
            navigation.fly_move =
                Vec3{(ImGui::IsKeyDown(ImGuiKey_D) ? 1.0F : 0.0F) -
                         (ImGui::IsKeyDown(ImGuiKey_A) ? 1.0F : 0.0F),
                     (ImGui::IsKeyDown(ImGuiKey_E) ? 1.0F : 0.0F) -
                         (ImGui::IsKeyDown(ImGuiKey_Q) ? 1.0F : 0.0F),
                     (ImGui::IsKeyDown(ImGuiKey_W) ? 1.0F : 0.0F) -
                         (ImGui::IsKeyDown(ImGuiKey_S) ? 1.0F : 0.0F)};
            navigation.fly_speed_scale =
                shift ? 3.0F : (alt ? 0.333333F : 1.0F);
        }
    }
    control_.update(navigation);

    if (!scene.has_camera(camera_)) {
        ImGui::End();
        return;
    }
    Camera& scene_camera = scene.camera(camera_);
    scene_camera.set_transform(control_.transform());
    scene_camera.set_fov_degrees(control_.fov_degrees());

    Document* document = context.document();
    GizmoInput gizmo_input{};
    gizmo_input.hovered = hovered_ && !navigating_;
    gizmo_input.pointer = io.MousePos;
    const Vec2 ndc = to_ndc(io.MousePos, view_);
    gizmo_input.ray.origin = scene_camera.project_ray_origin(ndc, aspect);
    gizmo_input.ray.direction = scene_camera.project_ray_normal(ndc, aspect);
    gizmo_input.pressed =
        gizmo_input.hovered && ImGui::IsMouseClicked(ImGuiMouseButton_Left);
    gizmo_input.down = left_down;
    gizmo_input.released = ImGui::IsMouseReleased(ImGuiMouseButton_Left);
    if (!io.WantTextInput && gizmo_.active()) {
        gizmo_input.cancel = ImGui::IsKeyPressed(ImGuiKey_Escape, false);
        gizmo_input.constrain_plane = shift;
        for (std::int32_t axis = 0; axis < 3; ++axis) {
            if (ImGui::IsKeyPressed(constrain_keys[axis], false)) {
                gizmo_input.constrain_axis = axis;
            }
        }
    }

    OverlayInput overlay{};
    overlay.pointer = Vec2{io.MousePos.x, io.MousePos.y};
    overlay.hovered = hovered_ && !navigating_;
    overlay.pressed =
        overlay.hovered && ImGui::IsMouseClicked(ImGuiMouseButton_Left);
    overlay.down = left_down;
    overlay.released = ImGui::IsMouseReleased(ImGuiMouseButton_Left);
    overlay.cancel =
        !io.WantTextInput && ImGui::IsKeyPressed(ImGuiKey_Escape, false);
    overlay.control = ctrl;
    overlay.shift = shift;
    overlay.alt = alt;
    const bool overlay_used =
        context.subsystems.update_overlays(context, overlay);

    bool gizmo_used = false;
    if (document != nullptr && context.settings.show_gizmos && !navigating_ &&
        !overlay_used) {
        ImDrawList* list = ImGui::GetWindowDrawList();
        list->PushClipRect(view_.input_min,
                           ImVec2{view_.input_min.x + view_.input_size.x,
                                  view_.input_min.y + view_.input_size.y},
                           true);
        const GizmoDraw draw{
            list, scene_camera,
            GizmoView{view_.image_min, view_.image_size, aspect}};
        gizmo_used = gizmo_.update(context, draw, gizmo_input, mode_, space_,
                                   document->selection().primary());
        list->PopClipRect();
    }

    if (document != nullptr && hovered_ && !navigating_ && !gizmo_used &&
        !overlay_used && ImGui::IsMouseReleased(ImGuiMouseButton_Left) &&
        io.MouseDragMaxDistanceSqr[ImGuiMouseButton_Left] <
            (io.MouseDragThreshold * io.MouseDragThreshold)) {
        const PickResult hit = pick_node(context.components, context.assets,
                                         document->content(), gizmo_input.ray);
        if (hit.hit()) {
            if (io.KeyCtrl) {
                document->selection().toggle(hit.node);
            } else {
                document->selection().set(hit.node);
            }
        } else if (!io.KeyCtrl) {
            document->selection().clear();
        }
    }

    draw_overlay(context, scene_camera);
    ImGui::End();
}

} // namespace voxel::editor
