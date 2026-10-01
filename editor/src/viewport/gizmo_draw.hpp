#pragma once

#include <imgui.h>
#include <optional>
#include <voxel/camera.hpp>
#include <voxel/math.hpp>

namespace voxel::editor {

/** @brief The screen rectangle and aspect ratio that world positions are
 * projected into. */
struct GizmoView {
    ImVec2 min{};
    ImVec2 size{};
    float aspect{1.0F};
};

/** @brief Line color and thickness. */
struct GizmoStroke {
    ImU32 color{};
    float thickness{1.0F};
};

/** @brief A line segment in world space. */
struct GizmoSegment {
    Vec3 from{};
    Vec3 to{};
};

/** @brief A circle in world space, given by center, plane normal and radius. */
struct GizmoCircle {
    Vec3 center{};
    Vec3 normal{};
    float radius{};
};

/** @brief A cone in world space, given by apex, axis direction, half angle in
 * degrees and length. */
struct GizmoCone {
    Vec3 apex{};
    Vec3 direction{};
    float angle_degrees{};
    float range{};
};

/** @brief A ground grid centered on the origin: half extent, line spacing and
 * the colors of minor and major lines. */
struct GizmoGrid {
    float extent{};
    float spacing{};
    ImU32 minor{};
    ImU32 major{};
};

/** @brief Draws wireframe gizmos into an ImGui draw list by projecting
 * world-space shapes through a camera. */
class GizmoDraw final {
  public:
    /**
     * @brief Creates a drawer; the draw list and camera must outlive it.
     * @param list Draw list to add to.
     * @param camera Camera to project through.
     * @param view Screen rectangle and aspect to project into.
     */
    GizmoDraw(ImDrawList* list, const Camera& camera, GizmoView view);

    /**
     * @brief Projects a world position to screen pixels.
     * @param world World-space position.
     * @return The screen position, or nullopt when it is behind the camera.
     */
    [[nodiscard]] std::optional<ImVec2> project(Vec3 world) const;
    /**
     * @brief Estimates the on-screen size of one meter at a world position.
     * @param world World-space position.
     */
    [[nodiscard]] float pixels_per_meter(Vec3 world) const;
    /** @brief Returns the draw list being added to. */
    [[nodiscard]] ImDrawList* list() const noexcept;

    /**
     * @brief Draws a segment; nothing is drawn when an end is behind the
     * camera.
     * @param segment World-space segment.
     * @param stroke Color and thickness.
     */
    void line(const GizmoSegment& segment, GizmoStroke stroke) const;
    /**
     * @brief Draws a segment with a filled arrow head at its end.
     * @param segment World-space segment, from tail to tip.
     * @param stroke Color and thickness.
     */
    void arrow(const GizmoSegment& segment, GizmoStroke stroke) const;
    /**
     * @brief Draws the twelve edges of a transformed box.
     * @param transform Local-to-world transform.
     * @param local Box in local space.
     * @param stroke Color and thickness.
     */
    void box(const Transform& transform, const Aabb& local,
             GizmoStroke stroke) const;
    /**
     * @brief Draws a circle as a polyline.
     * @param circle World-space circle.
     * @param stroke Color and thickness.
     */
    void circle(const GizmoCircle& circle, GizmoStroke stroke) const;
    /**
     * @brief Draws a cone as its base circle and four edges to the apex.
     * @param cone World-space cone.
     * @param color Line color.
     */
    void cone(const GizmoCone& cone, ImU32 color) const;
    /**
     * @brief Draws a ring with a filled dot at a world position.
     * @param center World-space position.
     * @param radius Ring radius in pixels.
     * @param stroke Color and thickness.
     */
    void marker(Vec3 center, float radius, GizmoStroke stroke) const;
    /**
     * @brief Draws text at a world position.
     * @param world World-space position.
     * @param color Text color.
     * @param text Null-terminated text.
     */
    void label(Vec3 world, ImU32 color, const char* text) const;
    /**
     * @brief Draws a grid on the XZ plane; every tenth line uses the major
     * color.
     * @param plan Extent, spacing and colors; nothing is drawn for a
     * non-positive spacing.
     */
    void grid(const GizmoGrid& plan) const;

  private:
    ImDrawList* list_{};
    const Camera* camera_{};
    GizmoView view_{};
};

} // namespace voxel::editor
