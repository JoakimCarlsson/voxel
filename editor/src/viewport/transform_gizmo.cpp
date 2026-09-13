#include "viewport/transform_gizmo.hpp"

#include "app/editor_context.hpp"
#include "app/theme.hpp"
#include "document/prefab_edit.hpp"
#include "preview/preview.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <memory>
#include <optional>

namespace voxel::editor {
namespace {

constexpr float handle_pixels = 90.0F;
constexpr float rotate_pixels = 100.0F;
constexpr float hit_pixels = 9.0F;
constexpr float screen_handle_pixels = 12.0F;
constexpr float axis_thickness = 2.0F;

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

[[nodiscard]] Basis parent_basis(const Prefab& prefab,
                                 std::int32_t node) noexcept {
    const std::int32_t parent =
        prefab.nodes()[static_cast<std::size_t>(node)].parent;
    if (parent < 0) {
        return Basis{};
    }
    return global_transform(prefab, parent).basis;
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

bool TransformGizmo::update(EditorContext& context, const GizmoDraw& draw,
                            const GizmoInput& input, GizmoMode mode,
                            GizmoSpace space, std::int32_t node) {
    Document* document = context.document();
    if (document == nullptr || mode == GizmoMode::Select ||
        !is_valid_node(document->prefab(), node)) {
        cancel();
        return false;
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
                const Vec3 tip =
                    origin + (axis_vector(frame, axis) * length_meters);
                const std::optional<ImVec2> screen_tip = draw.project(tip);
                if (!screen_tip.has_value()) {
                    continue;
                }
                float distance = 0.0F;
                if (mode == GizmoMode::Move) {
                    distance = segment_distance(input.pointer, *screen_origin,
                                                *screen_tip);
                } else {
                    const float dx = input.pointer.x - screen_origin->x;
                    const float dy = input.pointer.y - screen_origin->y;
                    const float radius = std::sqrt((dx * dx) + (dy * dy));
                    const float wanted = length_meters * per_meter;
                    const Vec3 normal = axis_vector(frame, axis);
                    const float facing =
                        std::fabs(dot(normal, input.ray.direction));
                    distance =
                        std::fabs(radius - wanted) + ((1.0F - facing) * 0.0F);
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
            grab_basis_ = frame;
            if (dragging_ == Handle::Screen) {
                const std::optional<Vec3> point =
                    ray_plane_point(input.ray, origin, -input.ray.direction);
                grab_point_ = point.value_or(origin);
            } else {
                const int axis =
                    static_cast<int>(static_cast<std::uint8_t>(dragging_) -
                                     static_cast<std::uint8_t>(Handle::AxisX));
                const Vec3 direction = axis_vector(frame, axis);
                if (mode == GizmoMode::Move) {
                    grab_point_ =
                        closest_point_on_axis(input.ray, origin, direction);
                } else {
                    const std::optional<Vec3> point =
                        ray_plane_point(input.ray, origin, direction);
                    const Vec3 reference = point.value_or(origin) - origin;
                    const Vec3 first = normalize(
                        cross(direction, std::fabs(direction.y) < 0.9F
                                             ? world_up
                                             : Vec3{1.0F, 0.0F, 0.0F}));
                    const Vec3 second = cross(direction, first);
                    grab_angle_ = std::atan2(dot(reference, second),
                                             dot(reference, first));
                }
            }
        }
    }

    bool changed = false;
    if (dragging_ != Handle::None && node_ == node) {
        PrefabNode working = prefab.nodes()[static_cast<std::size_t>(node)];
        if (dragging_ == Handle::Screen) {
            const std::optional<Vec3> point =
                ray_plane_point(input.ray, grab_origin_, -input.ray.direction);
            if (point.has_value()) {
                const Vec3 delta = *point - grab_point_;
                const Basis parent = parent_basis(prefab, node);
                working.transform.origin =
                    before_.transform.origin + (inverse(parent) * delta);
                changed = true;
            }
        } else {
            const int axis =
                static_cast<int>(static_cast<std::uint8_t>(dragging_) -
                                 static_cast<std::uint8_t>(Handle::AxisX));
            const Vec3 direction = axis_vector(grab_basis_, axis);
            if (mode == GizmoMode::Move) {
                const Vec3 point =
                    closest_point_on_axis(input.ray, grab_origin_, direction);
                const Vec3 delta = point - grab_point_;
                const Basis parent = parent_basis(prefab, node);
                working.transform.origin =
                    before_.transform.origin + (inverse(parent) * delta);
                changed = true;
            } else {
                const std::optional<Vec3> point =
                    ray_plane_point(input.ray, grab_origin_, direction);
                if (point.has_value()) {
                    const Vec3 reference = *point - grab_origin_;
                    const Vec3 first = normalize(
                        cross(direction, std::fabs(direction.y) < 0.9F
                                             ? world_up
                                             : Vec3{1.0F, 0.0F, 0.0F}));
                    const Vec3 second = cross(direction, first);
                    const float angle = std::atan2(dot(reference, second),
                                                   dot(reference, first));
                    const Quat rotation =
                        quat_from_axis_angle(direction, angle - grab_angle_);
                    const Basis parent = parent_basis(prefab, node);
                    const Basis turn = basis_from_quat(rotation);
                    const Basis local_rotation =
                        inverse(parent) * turn * parent;
                    working.transform.basis =
                        local_rotation * before_.transform.basis;
                    const Vec3 offset = grab_node_origin_ - grab_origin_;
                    const Vec3 swing =
                        (grab_origin_ + (turn * offset)) - grab_node_origin_;
                    working.transform.origin =
                        before_.transform.origin + (inverse(parent) * swing);
                    changed = true;
                }
            }
        }
        if (changed) {
            document->preview_node(node, working);
        }
        if (input.released || !input.down) {
            const PrefabNode after =
                prefab.nodes()[static_cast<std::size_t>(node)];
            if (!(after == before_)) {
                document->apply(std::make_unique<SetNodeCommand>(
                    node, before_, after,
                    mode == GizmoMode::Move ? "Move" : "Rotate",
                    DocumentChange::Node));
            }
            dragging_ = Handle::None;
            node_ = -1;
        }
    }

    for (int axis = 0; axis < 3; ++axis) {
        const Handle handle = static_cast<Handle>(
            static_cast<std::uint8_t>(Handle::AxisX) + axis);
        const bool lit = hovered_ == handle || dragging_ == handle;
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
    }
    if (mode == GizmoMode::Move && screen_origin.has_value()) {
        const ImU32 color =
            hovered_ == Handle::Screen || dragging_ == Handle::Screen
                ? palette().accent
                : palette().text_secondary;
        draw.list()->AddCircle(*screen_origin, screen_handle_pixels, color, 0,
                               1.0F);
    }
    return changed || dragging_ != Handle::None || hovered_ != Handle::None;
}

} // namespace voxel::editor
