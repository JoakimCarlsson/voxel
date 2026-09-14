#include "viewport/viewport.hpp"

#include "app/console_log.hpp"
#include "app/editor_context.hpp"
#include "app/settings.hpp"
#include "app/subsystem.hpp"
#include "app/theme.hpp"
#include "document/document_edit.hpp"
#include "preview/preview.hpp"
#include "run/game_launcher.hpp"
#include "viewport/gizmo_draw.hpp"
#include "viewport/picking.hpp"

#include <algorithm>
#include <array>
#include <cstddef>
#include <cstdint>
#include <string>

namespace voxel::editor {
namespace {

constexpr float grid_extent = 20.0F;
constexpr float grid_spacing = 0.5F;
constexpr float toolbar_spacing = 4.0F;
constexpr float origin_focus_extent = 1.0F;
constexpr std::array<ImGuiKey, 3> constrain_keys{ImGuiKey_X, ImGuiKey_Y,
                                                 ImGuiKey_Z};

[[nodiscard]] ImU32 faded(ImU32 color, int alpha) noexcept {
    return (color & 0x00FFFFFFU) |
           (static_cast<ImU32>(alpha) << IM_COL32_A_SHIFT);
}

[[nodiscard]] Vec2 to_ndc(ImVec2 pointer, const ViewportView& view) noexcept {
    const float x = ((pointer.x - view.image_min.x) / view.image_size.x);
    const float y = ((pointer.y - view.image_min.y) / view.image_size.y);
    return Vec2{(x * 2.0F) - 1.0F, 1.0F - (y * 2.0F)};
}

bool tool_button(const char* label, bool selected) {
    ImGui::PushStyleColor(
        ImGuiCol_Button,
        to_vec4(selected ? palette().input_active : palette().input_field));
    const bool pressed = ImGui::Button(label);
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

void Viewport::draw_document_tabs(EditorContext& context) {
    if (context.documents.empty()) {
        return;
    }
    if (!ImGui::BeginTabBar("documents",
                            ImGuiTabBarFlags_Reorderable |
                                ImGuiTabBarFlags_AutoSelectNewTabs)) {
        return;
    }
    for (std::size_t index = 0; index < context.documents.size(); ++index) {
        Document& document = context.documents.at(index);
        bool open = true;
        ImGui::PushID(static_cast<int>(index));
        const std::string label = document.tab_label();
        if (ImGui::BeginTabItem(label.c_str(), &open, ImGuiTabItemFlags_None)) {
            context.documents.set_current(index);
            ImGui::EndTabItem();
        }
        ImGui::PopID();
        if (!open) {
            context.documents.set_current(index);
            context.actions.request(EditorAction::CloseDocument);
        }
    }
    ImGui::EndTabBar();
}

void Viewport::draw_toolbar(EditorContext& context) {
    if (tool_button("Scene", centre_ == CentreView::Scene)) {
        set_centre(CentreView::Scene);
    }
    ImGui::SameLine(0.0F, toolbar_spacing);
    if (tool_button("Game", centre_ == CentreView::Game)) {
        set_centre(CentreView::Game);
    }
    ImGui::SameLine(0.0F, toolbar_spacing * 3.0F);
    if (centre_ == CentreView::Game) {
        if (context.launcher.running()) {
            ImGui::PushStyleColor(ImGuiCol_Text,
                                  to_vec4(palette().text_secondary));
            ImGui::TextUnformatted(context.launcher.embedded()
                                       ? "The game is running in this panel"
                                       : "The game is running in its own "
                                         "window");
            ImGui::PopStyleColor();
        } else {
            ImGui::PushStyleColor(ImGuiCol_Text,
                                  to_vec4(palette().text_disabled));
            ImGui::TextUnformatted("Press Play to run the game here");
            ImGui::PopStyleColor();
        }
        return;
    }
    if (tool_button("Select", mode_ == GizmoMode::Select)) {
        context.actions.request(EditorAction::ToolSelect);
    }
    ImGui::SameLine(0.0F, toolbar_spacing);
    if (tool_button("Move", mode_ == GizmoMode::Move)) {
        context.actions.request(EditorAction::ToolMove);
    }
    ImGui::SameLine(0.0F, toolbar_spacing);
    if (tool_button("Rotate", mode_ == GizmoMode::Rotate)) {
        context.actions.request(EditorAction::ToolRotate);
    }
    ImGui::SameLine(0.0F, toolbar_spacing * 3.0F);
    if (tool_button(space_ == GizmoSpace::Local ? "Local" : "World", false)) {
        context.actions.request(EditorAction::ToggleLocalSpace);
    }
    ImGui::SameLine(0.0F, toolbar_spacing * 3.0F);
    ImGui::Checkbox("Grid", &context.settings.show_grid);
    ImGui::SameLine(0.0F, toolbar_spacing);
    ImGui::Checkbox("Gizmos", &context.settings.show_gizmos);

    const Preview& preview = context.preview;
    if (!preview.error().empty()) {
        ImGui::SameLine(0.0F, toolbar_spacing * 3.0F);
        ImGui::PushStyleColor(ImGuiCol_Text, to_vec4(palette().error));
        ImGui::TextUnformatted(preview.error().c_str());
        ImGui::PopStyleColor();
    }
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

    const ImGuiWindowFlags flags =
        ImGuiWindowFlags_NoBackground | ImGuiWindowFlags_NoDecoration |
        ImGuiWindowFlags_NoDocking | ImGuiWindowFlags_NoSavedSettings |
        ImGuiWindowFlags_NoScrollWithMouse |
        ImGuiWindowFlags_NoBringToFrontOnFocus | ImGuiWindowFlags_NoNavFocus;
    ImGui::SetNextWindowPos(area.min);
    ImGui::SetNextWindowSize(area.size);
    ImGui::SetNextWindowBgAlpha(0.0F);
    if (!ImGui::Begin("Viewport", nullptr, flags)) {
        ImGui::End();
        return;
    }

    draw_document_tabs(context);
    draw_toolbar(context);

    const ImVec2 surface = ImGui::GetContentRegionAvail();
    view_.input_min = ImGui::GetCursorScreenPos();
    view_.input_size =
        ImVec2{std::max(surface.x, 1.0F), std::max(surface.y, 1.0F)};
    ImGui::InvisibleButton("surface", view_.input_size,
                           ImGuiButtonFlags_MouseButtonLeft |
                               ImGuiButtonFlags_MouseButtonRight |
                               ImGuiButtonFlags_MouseButtonMiddle);
    hovered_ = ImGui::IsItemHovered();

    if (centre_ == CentreView::Game) {
        navigating_ = false;
        ImGui::End();
        return;
    }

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

    bool gizmo_used = false;
    if (document != nullptr && context.settings.show_gizmos && !navigating_) {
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
        ImGui::IsMouseReleased(ImGuiMouseButton_Left) &&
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
