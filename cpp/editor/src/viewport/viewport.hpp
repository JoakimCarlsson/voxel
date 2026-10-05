#pragma once

#include "app/authoring.hpp"
#include "app/layout.hpp"
#include "viewport/game_view.hpp"
#include "viewport/transform_gizmo.hpp"

#include <cstdint>
#include <imgui.h>
#include <optional>
#include <span>
#include <vector>
#include <voxel/app.hpp>
#include <voxel/desktop.hpp>
#include <voxel/handle.hpp>
#include <voxel/scene.hpp>

namespace voxel::editor {

struct EditorContext;

/** @brief Which view fills the centre of the editor: the scene or the game. */
enum class CentreView : std::uint8_t { Scene, Game };

/** @brief Screen rectangles of the viewport: the full scene image, the area
 * that takes input, and the aspect ratio. */
struct ViewportView {
    ImVec2 image_min{};
    ImVec2 image_size{};
    ImVec2 input_min{};
    ImVec2 input_size{};
    float aspect{1.0F};
};

/** @brief The editor's centre area: scene and game tabs, the navigation camera,
 * overlays, picking and the transform gizmo. */
class Viewport final {
  public:
    /**
     * @brief Sets the scene camera the viewport controls.
     * @param camera Camera handle.
     */
    void set_camera(CameraHandle camera) noexcept;
    /** @brief Returns the scene camera the viewport controls. */
    [[nodiscard]] CameraHandle camera() const noexcept;
    /** @brief Returns the navigation camera state. */
    [[nodiscard]] EditorCamera& control() noexcept;

    /** @brief Returns the view currently shown in the centre. */
    [[nodiscard]] CentreView centre() const noexcept;
    /**
     * @brief Switches the centre view, selecting its tab on the next draw and
     * cancelling any gizmo drag.
     * @param centre View to show.
     */
    void set_centre(CentreView centre) noexcept;

    /** @brief Returns the active tool. */
    [[nodiscard]] GizmoMode mode() const noexcept;
    /**
     * @brief Selects a tool and cancels any gizmo drag.
     * @param mode Tool to use.
     */
    void set_mode(GizmoMode mode) noexcept;
    /** @brief Returns whether gizmo axes are world or local. */
    [[nodiscard]] GizmoSpace space() const noexcept;
    /** @brief Switches between world and local gizmo axes. */
    void toggle_space() noexcept;

    /**
     * @brief Frames the primary selected node, or the whole document when
     * nothing is selected.
     * @param context Editor state.
     */
    void focus_selection(EditorContext& context);
    /** @brief Frames the region around the world origin. */
    void focus_origin();
    /**
     * @brief Draws the viewport window for one frame: tabs, navigation,
     * overlays, the gizmo and click selection; in the Game view it draws the
     * game surface instead.
     * @param context Editor state.
     * @param scene Scene whose camera is driven.
     * @param frame Timing and aspect of the frame.
     * @param area Screen area available to the viewport.
     */
    void draw(EditorContext& context, Scene& scene, const FrameInfo& frame,
              const DockArea& area);

    /** @brief Returns the rectangles of the viewport as of the last draw. */
    [[nodiscard]] const ViewportView& view() const noexcept;
    /** @brief Returns where the game window belongs, as of the last draw. */
    [[nodiscard]] const GameSurface& game_surface() const noexcept;
    /** @brief Returns the popup rectangles that overlap the game surface and
     * must be cut out of the embedded window. */
    [[nodiscard]] std::span<const WindowRect> game_cutouts() const noexcept;
    /** @brief Returns the Game panel's resolution and zoom. */
    [[nodiscard]] GameViewSettings& game_settings() noexcept;
    /** @brief Tells whether the camera is being moved by the pointer. */
    [[nodiscard]] bool navigating() const noexcept;

  private:
    /** @brief Draws the Scene and Game tabs and tracks which one is selected.
     */
    void draw_view_tabs();
    /**
     * @brief Draws the tool buttons and the display toggles over the scene
     * view.
     * @param context Editor state.
     */
    void draw_scene_overlays(EditorContext& context);
    /**
     * @brief Draws the axis indicator, the ground grid, component gizmos and
     * the bounds of selected nodes.
     * @param context Editor state.
     * @param scene_camera Camera to project through.
     */
    void draw_overlay(EditorContext& context, const Camera& scene_camera) const;

    EditorCamera control_;
    TransformGizmo gizmo_;
    CameraHandle camera_{};
    CentreView centre_{CentreView::Scene};
    GizmoMode mode_{GizmoMode::Move};
    GizmoSpace space_{GizmoSpace::World};
    ViewportView view_{};
    GameViewSettings game_{};
    GameSurface game_surface_{};
    std::vector<WindowRect> game_cutouts_;
    std::optional<CentreView> pending_centre_{};
    bool navigating_{false};
    bool hovered_{false};
};

} // namespace voxel::editor
