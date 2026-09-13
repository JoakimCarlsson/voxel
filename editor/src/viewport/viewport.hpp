#pragma once

#include "app/layout.hpp"
#include "preview/editor_camera.hpp"
#include "viewport/transform_gizmo.hpp"

#include <cstdint>
#include <imgui.h>
#include <voxel/app.hpp>
#include <voxel/handle.hpp>
#include <voxel/scene.hpp>

namespace voxel::editor {

struct EditorContext;

enum class CentreView : std::uint8_t { Scene, Game };

struct ViewportView {
    ImVec2 image_min{};
    ImVec2 image_size{};
    ImVec2 input_min{};
    ImVec2 input_size{};
    float aspect{1.0F};
};

class Viewport final {
  public:
    void set_camera(CameraHandle camera) noexcept;
    [[nodiscard]] CameraHandle camera() const noexcept;
    [[nodiscard]] EditorCamera& control() noexcept;

    [[nodiscard]] CentreView centre() const noexcept;
    void set_centre(CentreView centre) noexcept;

    [[nodiscard]] GizmoMode mode() const noexcept;
    void set_mode(GizmoMode mode) noexcept;
    [[nodiscard]] GizmoSpace space() const noexcept;
    void toggle_space() noexcept;

    void focus_selection(EditorContext& context);
    void focus_origin();
    void draw(EditorContext& context, Scene& scene, const FrameInfo& frame,
              const DockArea& area);

    [[nodiscard]] const ViewportView& view() const noexcept;
    [[nodiscard]] bool navigating() const noexcept;

  private:
    void draw_toolbar(EditorContext& context);
    void draw_document_tabs(EditorContext& context);
    void draw_overlay(EditorContext& context, const Camera& scene_camera) const;

    EditorCamera control_;
    TransformGizmo gizmo_;
    CameraHandle camera_{};
    CentreView centre_{CentreView::Scene};
    GizmoMode mode_{GizmoMode::Move};
    GizmoSpace space_{GizmoSpace::World};
    ViewportView view_{};
    bool navigating_{false};
    bool hovered_{false};
};

} // namespace voxel::editor
