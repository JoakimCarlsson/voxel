#include "viewport/transform_gizmo.hpp"

#include "app/editor_context.hpp"
#include "app/theme.hpp"
#include "document/prefab_edit.hpp"
#include "preview/preview.hpp"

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

[[nodiscard]] Vec3 axis_vector(const Basis& basis, int axis) noexcept {
    if (axis == 0) {
        return normalize(basis.x);
    }
    if (axis == 1) {
        return normalize(basis.y);
    }
    return normalize(basis.z);
}

[[nodiscard]] ImU32 axis_color(int axis) noexcept {
    if (axis == 0) {
        return palette().axis_x;
    }
    if (axis == 1) {
        return palette().axis_y;
    }
    return palette().axis_z;
}

[[nodiscard]] ImU32 guide_color(int axis) noexcept {
    return (axis_color(axis) & 0x00FFFFFFU) |
           (static_cast<ImU32>(guide_alpha) << IM_COL32_A_SHIFT);
}

[[nodiscard]] Basis parent_basis(const Prefab& prefab,
                                 std::int32_t node) noexcept {
    const std::int32_t parent =
        prefab.nodes()[static_cast<std::size_t>(node)].parent;
    if (parent < 0) {
        return Basis{};
    }
    return global_transform(prefab, parent).basis;
}

[[nodiscard]] Vec3 plane_tangent(Vec3 normal) noexcept {
    return normalize(cross(normal, std::fabs(normal.y) < 0.9F
                                       ? world_up
                                       : Vec3{1.0F, 0.0F, 0.0F}));
}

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
    node_ = -1;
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
                            GizmoSpace space, std::int32_t node) {
    Document* document = context.document();
    if (document == nullptr || mode == GizmoMode::Select ||
        !is_valid_node(document->prefab(), node)) {
        cancel();
        return false;
    }
    if (dragging_ != Handle::None && node_ != node) {
        cancel();
    }

    const Prefab& prefab = document->prefab();
    const Transform global = global_transform(prefab, node);
    const Vec3 origin = node_pivot(context.assets, prefab, node);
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
            before_ = prefab.nodes()[static_cast<std::size_t>(node)];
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
            document->preview_node(node, before_);
            anchor(input.ray, mode);
        }

        const int axis = handle_axis(dragging_);
        const Basis parent = parent_basis(prefab, node);
        PrefabNode working = before_;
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
                working.transform.origin =
                    before_.transform.origin +
                    (inverse(parent) * (*point - grab_point_));
                changed = true;
            }
        } else {
            const Vec3 normal =
                axis < 0 ? grab_normal_ : axis_vector(grab_basis_, axis);
            const float angle = plane_angle(input.ray, grab_origin_, normal);
            const Basis turn = basis_from_quat(
                quat_from_axis_angle(normal, angle - grab_angle_));
            working.transform.basis =
                (inverse(parent) * turn * parent) * before_.transform.basis;
            const Vec3 offset = grab_node_origin_ - grab_origin_;
            const Vec3 swing =
                (grab_origin_ + (turn * offset)) - grab_node_origin_;
            working.transform.origin =
                before_.transform.origin + (inverse(parent) * swing);
            changed = true;
        }
        if (changed) {
            document->preview_node(node, working);
        }

        if (input.cancel) {
            document->preview_node(node, before_);
            cancel();
            finished = true;
        } else if (input.released || !input.down) {
            const PrefabNode after =
                prefab.nodes()[static_cast<std::size_t>(node)];
            if (!(after == before_)) {
                document->apply(std::make_unique<SetNodeCommand>(
                    node, before_, after,
                    mode == GizmoMode::Move ? "Move" : "Rotate",
                    DocumentChange::Node));
            }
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
