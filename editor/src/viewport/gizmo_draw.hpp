#pragma once

#include <imgui.h>
#include <optional>
#include <voxel/camera.hpp>
#include <voxel/math.hpp>

namespace voxel::editor {

struct GizmoView {
    ImVec2 min{};
    ImVec2 size{};
    float aspect{1.0F};
};

struct GizmoStroke {
    ImU32 color{};
    float thickness{1.0F};
};

struct GizmoSegment {
    Vec3 from{};
    Vec3 to{};
};

struct GizmoCircle {
    Vec3 center{};
    Vec3 normal{};
    float radius{};
};

struct GizmoCone {
    Vec3 apex{};
    Vec3 direction{};
    float angle_degrees{};
    float range{};
};

struct GizmoGrid {
    float extent{};
    float spacing{};
    ImU32 minor{};
    ImU32 major{};
};

class GizmoDraw final {
  public:
    GizmoDraw(ImDrawList* list, const Camera& camera, GizmoView view);

    [[nodiscard]] std::optional<ImVec2> project(Vec3 world) const;
    [[nodiscard]] float pixels_per_meter(Vec3 world) const;
    [[nodiscard]] ImDrawList* list() const noexcept;

    void line(const GizmoSegment& segment, GizmoStroke stroke) const;
    void arrow(const GizmoSegment& segment, GizmoStroke stroke) const;
    void box(const Transform& transform, const Aabb& local,
             GizmoStroke stroke) const;
    void circle(const GizmoCircle& circle, GizmoStroke stroke) const;
    void cone(const GizmoCone& cone, ImU32 color) const;
    void marker(Vec3 center, float radius, GizmoStroke stroke) const;
    void label(Vec3 world, ImU32 color, const char* text) const;
    void grid(const GizmoGrid& plan) const;

  private:
    ImDrawList* list_{};
    const Camera* camera_{};
    GizmoView view_{};
};

} // namespace voxel::editor
