#include "viewport/gizmo_draw.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <numbers>
#include <utility>

namespace voxel::editor {
namespace {

constexpr float arrow_head_ratio = 0.22F;
constexpr float minimum_pixels_per_meter = 1e-3F;
constexpr int circle_segments = 48;
constexpr int cone_segments = 32;
constexpr int major_grid_step = 10;

/**
 * @brief Returns a unit vector perpendicular to an axis.
 * @param axis Axis direction.
 */
[[nodiscard]] Vec3 any_perpendicular(Vec3 axis) noexcept {
    const Vec3 reference =
        std::fabs(axis.y) < 0.9F ? world_up : Vec3{1.0F, 0.0F, 0.0F};
    return normalize(cross(reference, axis));
}

} // namespace

GizmoDraw::GizmoDraw(ImDrawList* list, const Camera& camera, GizmoView view)
    : list_{list}, camera_{&camera}, view_{view} {}

std::optional<ImVec2> GizmoDraw::project(Vec3 world) const {
    if (camera_->is_position_behind(world)) {
        return std::nullopt;
    }
    const std::optional<Vec2> ndc =
        camera_->unproject_position(world, view_.aspect);
    if (!ndc.has_value()) {
        return std::nullopt;
    }
    return ImVec2{view_.min.x + (((ndc->x * 0.5F) + 0.5F) * view_.size.x),
                  view_.min.y + ((0.5F - (ndc->y * 0.5F)) * view_.size.y)};
}

float GizmoDraw::pixels_per_meter(Vec3 world) const {
    const std::optional<ImVec2> here = project(world);
    const std::optional<ImVec2> there = project(world + camera_->right());
    if (!here.has_value() || !there.has_value()) {
        return minimum_pixels_per_meter;
    }
    const float dx = there->x - here->x;
    const float dy = there->y - here->y;
    return std::max(std::sqrt((dx * dx) + (dy * dy)), minimum_pixels_per_meter);
}

ImDrawList* GizmoDraw::list() const noexcept {
    return list_;
}

void GizmoDraw::line(const GizmoSegment& segment, GizmoStroke stroke) const {
    const std::optional<ImVec2> start = project(segment.from);
    const std::optional<ImVec2> end = project(segment.to);
    if (!start.has_value() || !end.has_value()) {
        return;
    }
    list_->AddLine(*start, *end, stroke.color, stroke.thickness);
}

void GizmoDraw::arrow(const GizmoSegment& segment, GizmoStroke stroke) const {
    line(segment, stroke);
    const Vec3 direction = segment.to - segment.from;
    const float span = length(direction);
    if (span <= 0.0F) {
        return;
    }
    const Vec3 axis = direction / span;
    const Vec3 side =
        any_perpendicular(axis) * (span * arrow_head_ratio * 0.45F);
    const Vec3 base = segment.to - (axis * (span * arrow_head_ratio));
    const std::optional<ImVec2> tip = project(segment.to);
    const std::optional<ImVec2> left = project(base + side);
    const std::optional<ImVec2> right = project(base - side);
    if (tip.has_value() && left.has_value() && right.has_value()) {
        list_->AddTriangleFilled(*tip, *left, *right, stroke.color);
    }
}

void GizmoDraw::box(const Transform& transform, const Aabb& local,
                    GizmoStroke stroke) const {
    const std::array<Vec3, 8> corners{
        Vec3{local.min.x, local.min.y, local.min.z},
        Vec3{local.max.x, local.min.y, local.min.z},
        Vec3{local.max.x, local.max.y, local.min.z},
        Vec3{local.min.x, local.max.y, local.min.z},
        Vec3{local.min.x, local.min.y, local.max.z},
        Vec3{local.max.x, local.min.y, local.max.z},
        Vec3{local.max.x, local.max.y, local.max.z},
        Vec3{local.min.x, local.max.y, local.max.z}};
    std::array<Vec3, 8> world{};
    for (std::size_t index = 0; index < corners.size(); ++index) {
        world[index] = transform_point(transform, corners[index]);
    }
    constexpr std::array<std::pair<std::size_t, std::size_t>, 12> edges{
        {{0, 1},
         {1, 2},
         {2, 3},
         {3, 0},
         {4, 5},
         {5, 6},
         {6, 7},
         {7, 4},
         {0, 4},
         {1, 5},
         {2, 6},
         {3, 7}}};
    for (const auto& [first, second] : edges) {
        line(GizmoSegment{world[first], world[second]}, stroke);
    }
}

void GizmoDraw::circle(const GizmoCircle& circle, GizmoStroke stroke) const {
    const Vec3 axis = normalize(circle.normal);
    const Vec3 first = any_perpendicular(axis);
    const Vec3 second = cross(axis, first);
    Vec3 previous = circle.center + (first * circle.radius);
    for (int step = 1; step <= circle_segments; ++step) {
        const float angle =
            (2.0F * std::numbers::pi_v<float> * static_cast<float>(step)) /
            static_cast<float>(circle_segments);
        const Vec3 point = circle.center +
                           (first * (std::cos(angle) * circle.radius)) +
                           (second * (std::sin(angle) * circle.radius));
        line(GizmoSegment{previous, point}, stroke);
        previous = point;
    }
}

void GizmoDraw::cone(const GizmoCone& cone, ImU32 color) const {
    const GizmoStroke stroke{color, 1.0F};
    const Vec3 axis = normalize(cone.direction);
    const float half_angle =
        radians(std::clamp(cone.angle_degrees, 1.0F, 89.0F));
    const Vec3 center = cone.apex + (axis * cone.range);
    const float radius = cone.range * std::tan(half_angle);
    const Vec3 first = any_perpendicular(axis);
    const Vec3 second = cross(axis, first);

    Vec3 previous = center + (first * radius);
    for (int step = 1; step <= cone_segments; ++step) {
        const float angle =
            (2.0F * std::numbers::pi_v<float> * static_cast<float>(step)) /
            static_cast<float>(cone_segments);
        const Vec3 point = center + (first * (std::cos(angle) * radius)) +
                           (second * (std::sin(angle) * radius));
        line(GizmoSegment{previous, point}, stroke);
        previous = point;
    }
    line(GizmoSegment{cone.apex, center + (first * radius)}, stroke);
    line(GizmoSegment{cone.apex, center - (first * radius)}, stroke);
    line(GizmoSegment{cone.apex, center + (second * radius)}, stroke);
    line(GizmoSegment{cone.apex, center - (second * radius)}, stroke);
}

void GizmoDraw::marker(Vec3 center, float radius, GizmoStroke stroke) const {
    const std::optional<ImVec2> point = project(center);
    if (!point.has_value()) {
        return;
    }
    list_->AddCircle(*point, radius, stroke.color, 0, stroke.thickness);
    list_->AddCircleFilled(*point, radius * 0.35F, stroke.color);
}

void GizmoDraw::label(Vec3 world, ImU32 color, const char* text) const {
    const std::optional<ImVec2> point = project(world);
    if (!point.has_value()) {
        return;
    }
    list_->AddText(*point, color, text);
}

void GizmoDraw::grid(const GizmoGrid& plan) const {
    if (plan.spacing <= 0.0F) {
        return;
    }
    const int steps = static_cast<int>(plan.extent / plan.spacing);
    for (int step = -steps; step <= steps; ++step) {
        const float offset = static_cast<float>(step) * plan.spacing;
        const bool is_major = step % major_grid_step == 0;
        const GizmoStroke stroke{is_major ? plan.major : plan.minor, 1.0F};
        line(GizmoSegment{Vec3{offset, 0.0F, -plan.extent},
                          Vec3{offset, 0.0F, plan.extent}},
             stroke);
        line(GizmoSegment{Vec3{-plan.extent, 0.0F, offset},
                          Vec3{plan.extent, 0.0F, offset}},
             stroke);
    }
}

} // namespace voxel::editor
