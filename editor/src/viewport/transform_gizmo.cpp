#include "viewport/transform_gizmo.hpp"

#include "app/authoring.hpp"
#include "app/editor_context.hpp"
#include "app/theme.hpp"

#include <algorithm>
#include <cmath>
#include <limits>
#include <memory>
#include <numbers>
#include <optional>

namespace voxel::editor {
namespace {

constexpr float handle_pixels = 90.0F;
constexpr float rotate_pixels = 100.0F;
constexpr float hit_pixels = 9.0F;
constexpr float screen_handle_pixels = 12.0F;
constexpr float axis_thickness = 2.0F;
constexpr float guide_meters = 1000.0F;
constexpr int guide_alpha = 120;
constexpr int hit_segments = 48;

/**
 * @brief Returns the distance from a point to a segment, in pixels.
 * @param point Point to measure from.
 * @param from Segment start.
 * @param to Segment end.
 */
[[nodiscard]] float segment_distance(ImVec2 point, ImVec2 from,
                                     ImVec2 to) noexcept {
    const float dx = to.x - from.x;
    const float dy = to.y - from.y;
    const float square = (dx * dx) + (dy * dy);
    if (square <= 0.0F) {
        const float ox = point.x - from.x;
        const float oy = point.y - from.y;
        return std::sqrt((ox * ox) + (oy * oy));
    }
    float travel =
        (((point.x - from.x) * dx) + ((point.y - from.y) * dy)) / square;
    travel = std::clamp(travel, 0.0F, 1.0F);
    const float cx = from.x + (dx * travel) - point.x;
    const float cy = from.y + (dy * travel) - point.y;
    return std::sqrt((cx * cx) + (cy * cy));
}

/**
 * @brief Returns the unit vector of a basis axis.
 * @param basis Basis to read.
 * @param axis 0 for x, 1 for y, anything else for z.
 */
[[nodiscard]] Vec3 axis_vector(const Basis& basis, int axis) noexcept {
    if (axis == 0) {
        return normalize(basis.x);
    }
    if (axis == 1) {
        return normalize(basis.y);
    }
    return normalize(basis.z);
}

/**
 * @brief Returns the palette color of an axis.
 * @param axis 0 for x, 1 for y, anything else for z.
 */
[[nodiscard]] ImU32 axis_color(int axis) noexcept {
    if (axis == 0) {
        return palette().axis_x;
    }
    if (axis == 1) {
        return palette().axis_y;
    }
    return palette().axis_z;
}

/**
 * @brief Returns the translucent color of an axis guide line.
 * @param axis 0 for x, 1 for y, anything else for z.
 */
[[nodiscard]] ImU32 guide_color(int axis) noexcept {
    return (axis_color(axis) & 0x00FFFFFFU) |
           (static_cast<ImU32>(guide_alpha) << IM_COL32_A_SHIFT);
}

/**
 * @brief Returns the global rotation of a node's parent, or identity at the
 * root.
 * @param document Document holding the node.
 * @param node Node whose parent is wanted.
 */
[[nodiscard]] Basis parent_basis(const EntityDocument& document,
                                 Guid node) noexcept {
    const Guid parent = node_parent(document, node);
    if (!parent.valid()) {
        return Basis{};
    }
    return node_global_transform(document, parent).basis;
}

/**
 * @brief Returns a unit vector in the plane with the given normal.
 * @param normal Plane normal.
 */
[[nodiscard]] Vec3 plane_tangent(Vec3 normal) noexcept {
    return normalize(cross(normal, std::fabs(normal.y) < 0.9F
                                       ? world_up
                                       : Vec3{1.0F, 0.0F, 0.0F}));
}

/**
 * @brief Returns the screen distance from the pointer to a projected circle.
 * @param draw Drawing helper used to project.
 * @param pointer Pointer position in pixels.
 * @param circle World-space circle.
 */
[[nodiscard]] float circle_distance(const GizmoDraw& draw, ImVec2 pointer,
                                    const GizmoCircle& circle) noexcept {
    const Vec3 axis = normalize(circle.normal);
    const Vec3 first = plane_tangent(axis);
    const Vec3 second = cross(axis, first);
    float best = std::numeric_limits<float>::max();
    std::optional<ImVec2> previous =
        draw.project(circle.center + (first * circle.radius));
    for (int step = 1; step <= hit_segments; ++step) {
        const float angle =
            (2.0F * std::numbers::pi_v<float> * static_cast<float>(step)) /
            static_cast<float>(hit_segments);
        const std::optional<ImVec2> point = draw.project(
            circle.center + (first * (std::cos(angle) * circle.radius)) +
            (second * (std::sin(angle) * circle.radius)));
        if (previous.has_value() && point.has_value()) {
            best = std::min(best, segment_distance(pointer, *previous, *point));
        }
        previous = point;
    }
    return best;
}

/**
 * @brief Returns the angle of the ray's hit point around an origin within a
 * plane.
 * @param ray Pointer ray.
 * @param origin Plane and angle origin.
 * @param normal Plane normal.
 */
[[nodiscard]] float plane_angle(const PickRay& ray, Vec3 origin,
                                Vec3 normal) noexcept {
    const std::optional<Vec3> point = ray_plane_point(ray, origin, normal);
    const Vec3 reference = point.value_or(origin) - origin;
    const Vec3 first = plane_tangent(normal);
    const Vec3 second = cross(normal, first);
    return std::atan2(dot(reference, second), dot(reference, first));
}

} // namespace

bool TransformGizmo::active() const noexcept {
    return dragging_ != Handle::None;
}

bool TransformGizmo::hovered() const noexcept {
    return hovered_ != Handle::None;
}

void TransformGizmo::cancel() noexcept {
    dragging_ = Handle::None;
    hovered_ = Handle::None;
    node_ = Guid{};
}

void TransformGizmo::anchor(const PickRay& ray, GizmoMode mode) noexcept {
    const int axis = handle_axis(dragging_);
    if (mode == GizmoMode::Rotate) {
        const Vec3 normal =
            axis < 0 ? grab_normal_ : axis_vector(grab_basis_, axis);
        grab_angle_ = plane_angle(ray, grab_origin_, normal);
        return;
    }
    if (axis < 0) {
        grab_point_ = ray_plane_point(ray, grab_origin_, grab_normal_)
                          .value_or(grab_origin_);
        return;
    }
    const Vec3 direction = axis_vector(grab_basis_, axis);
    if (handle_is_plane(dragging_)) {
        grab_point_ = ray_plane_point(ray, grab_origin_, direction)
                          .value_or(grab_origin_);
        return;
    }
    grab_point_ = closest_point_on_axis(ray, grab_origin_, direction);
}

bool TransformGizmo::update(EditorContext& context, const GizmoDraw& draw,
                            const GizmoInput& input, GizmoMode mode,
                            GizmoSpace space, Guid node) {
    Document* document = context.document();
    if (document == nullptr || mode == GizmoMode::Select ||
        !has_node(document->content(), node)) {
        cancel();
        return false;
    }
    if (dragging_ != Handle::None && node_ != node) {
        cancel();
    }

    const EntityDocument& content = document->content();
    const Transform global = node_global_transform(content, node);
    const Vec3 origin =
        node_pivot(context.components, context.assets, content, node);
    const float per_meter = draw.pixels_per_meter(origin);
    const float length_meters =
        (mode == GizmoMode::Rotate ? rotate_pixels : handle_pixels) / per_meter;
    const Basis frame = space == GizmoSpace::Local ? global.basis : Basis{};

    const std::optional<ImVec2> screen_origin = draw.project(origin);

    if (dragging_ == Handle::None) {
        hovered_ = Handle::None;
        if (input.hovered && screen_origin.has_value()) {
            float best = hit_pixels;
            for (int axis = 0; axis < 3; ++axis) {
                const Vec3 direction = axis_vector(frame, axis);
                float distance = 0.0F;
                if (mode == GizmoMode::Move) {
                    const std::optional<ImVec2> screen_tip =
                        draw.project(origin + (direction * length_meters));
                    if (!screen_tip.has_value()) {
                        continue;
                    }
                    distance = segment_distance(input.pointer, *screen_origin,
                                                *screen_tip);
                } else {
                    distance = circle_distance(
                        draw, input.pointer,
                        GizmoCircle{origin, direction, length_meters});
                }
                if (distance < best) {
                    best = distance;
                    hovered_ = static_cast<Handle>(
                        static_cast<std::uint8_t>(Handle::AxisX) + axis);
                }
            }
            if (mode == GizmoMode::Move && hovered_ == Handle::None) {
                const float dx = input.pointer.x - screen_origin->x;
                const float dy = input.pointer.y - screen_origin->y;
                if (std::sqrt((dx * dx) + (dy * dy)) < screen_handle_pixels) {
                    hovered_ = Handle::Screen;
                }
            }
        }
        if (input.pressed && hovered_ != Handle::None) {
            dragging_ = hovered_;
            node_ = node;
            before_ = node_transform(content, node);
            grab_origin_ = origin;
            grab_node_origin_ = global.origin;
            grab_normal_ = input.ray.direction * -1.0F;
            grab_basis_ = frame;
            anchor(input.ray, mode);
        }
    }

    bool changed = false;
    bool finished = false;
    if (dragging_ != Handle::None) {
        if (input.constrain_axis >= 0) {
            const auto base = static_cast<std::uint8_t>(
                input.constrain_plane ? Handle::PlaneX : Handle::AxisX);
            const auto wanted = static_cast<Handle>(
                base + static_cast<std::uint8_t>(input.constrain_axis));
            dragging_ = dragging_ == wanted ? Handle::Screen : wanted;
            preview_node_transform(*document, node, before_);
            anchor(input.ray, mode);
        }

        const int axis = handle_axis(dragging_);
        const Basis parent = parent_basis(content, node);
        Transform working = before_;
        if (mode == GizmoMode::Move) {
            std::optional<Vec3> point;
            if (axis < 0) {
                point = ray_plane_point(input.ray, grab_origin_, grab_normal_);
            } else if (handle_is_plane(dragging_)) {
                point = ray_plane_point(input.ray, grab_origin_,
                                        axis_vector(grab_basis_, axis));
            } else {
                point = closest_point_on_axis(input.ray, grab_origin_,
                                              axis_vector(grab_basis_, axis));
            }
            if (point.has_value()) {
                working.origin =
                    before_.origin + (inverse(parent) * (*point - grab_point_));
                changed = true;
            }
        } else {
            const Vec3 normal =
                axis < 0 ? grab_normal_ : axis_vector(grab_basis_, axis);
            const float angle = plane_angle(input.ray, grab_origin_, normal);
            const Basis turn = basis_from_quat(
                quat_from_axis_angle(normal, angle - grab_angle_));
            working.basis = (inverse(parent) * turn * parent) * before_.basis;
            const Vec3 offset = grab_node_origin_ - grab_origin_;
            const Vec3 swing =
                (grab_origin_ + (turn * offset)) - grab_node_origin_;
            working.origin = before_.origin + (inverse(parent) * swing);
            changed = true;
        }
        if (changed) {
            preview_node_transform(*document, node, working);
        }

        if (input.cancel) {
            preview_node_transform(*document, node, before_);
            cancel();
            finished = true;
        } else if (input.released || !input.down) {
            const Transform after = node_transform(content, node);
            commit_node_transform(*document, node, before_, after,
                                  mode == GizmoMode::Move ? "Move" : "Rotate");
            cancel();
            finished = true;
        }
    }

    for (int axis = 0; axis < 3; ++axis) {
        const auto line = static_cast<Handle>(
            static_cast<std::uint8_t>(Handle::AxisX) + axis);
        const auto plane = static_cast<Handle>(
            static_cast<std::uint8_t>(Handle::PlaneX) + axis);
        const bool lit =
            hovered_ == line || dragging_ == line || dragging_ == plane;
        const ImU32 color = lit ? palette().accent : axis_color(axis);
        const Vec3 direction = axis_vector(frame, axis);
        const GizmoStroke stroke{color, axis_thickness};
        if (mode == GizmoMode::Move) {
            draw.arrow(
                GizmoSegment{origin, origin + (direction * length_meters)},
                stroke);
        } else {
            draw.circle(GizmoCircle{origin, direction, length_meters}, stroke);
        }
        if (dragging_ == line) {
            draw.line(GizmoSegment{origin - (direction * guide_meters),
                                   origin + (direction * guide_meters)},
                      GizmoStroke{guide_color(axis), 1.0F});
        }
    }
    if (mode == GizmoMode::Move && screen_origin.has_value()) {
        const ImU32 color =
            hovered_ == Handle::Screen || dragging_ == Handle::Screen
                ? palette().accent
                : palette().text_secondary;
        draw.list()->AddCircle(*screen_origin, screen_handle_pixels, color, 0,
                               1.0F);
    }
    return changed || finished || dragging_ != Handle::None ||
           hovered_ != Handle::None;
}

} // namespace voxel::editor
