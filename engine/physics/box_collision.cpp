#include "physics/box_collision.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <limits>
#include <numbers>
#include <utility>

namespace voxel {

namespace {

constexpr std::uint32_t reference_b_flag = 0x80000000U;
constexpr std::uint32_t edge_contact_flag = 0x40000000U;
constexpr float parallel_edge_tolerance = 0.005F;
constexpr float reduction_bias = 0.95F;

[[nodiscard]] Vec3 axis_of(const Basis& basis, int index) noexcept {
    switch (index) {
    case 0:
        return basis.x;
    case 1:
        return basis.y;
    default:
        return basis.z;
    }
}

[[nodiscard]] float extent_of(Vec3 half_extents, int index) noexcept {
    switch (index) {
    case 0:
        return half_extents.x;
    case 1:
        return half_extents.y;
    default:
        return half_extents.z;
    }
}

[[nodiscard]] float projected_radius(const BoxPose& box, Vec3 n) noexcept {
    return std::fabs(dot(n, box.basis.x)) * box.half_extents.x +
           std::fabs(dot(n, box.basis.y)) * box.half_extents.y +
           std::fabs(dot(n, box.basis.z)) * box.half_extents.z;
}

[[nodiscard]] float separation_along(const BoxPose& a, const BoxPose& b,
                                     Vec3 n) noexcept {
    return std::fabs(dot(b.center - a.center, n)) - projected_radius(a, n) -
           projected_radius(b, n);
}

[[nodiscard]] Vec3 perpendicular(Vec3 n) noexcept {
    if (std::fabs(n.x) > 0.57735F) {
        return normalize(Vec3{n.y, -n.x, 0.0F});
    }
    return normalize(Vec3{0.0F, n.z, -n.y});
}

struct ClipVertex {
    Vec3 point{};
    std::uint32_t id{};
    std::uint32_t edge{};
};

struct Candidate {
    Vec3 point{};
    float separation{};
    std::uint32_t feature_id{};
};

using ClipPolygon = std::array<ClipVertex, 16>;

[[nodiscard]] std::uint32_t vertex_id(int face_axis, bool positive, int u_axis,
                                      bool u_positive, int v_axis,
                                      bool v_positive) noexcept {
    std::uint32_t id = 0;
    if (positive) {
        id |= 1U << face_axis;
    }
    if (u_positive) {
        id |= 1U << u_axis;
    }
    if (v_positive) {
        id |= 1U << v_axis;
    }
    return id;
}

std::size_t incident_face(const BoxPose& box, Vec3 reference_normal,
                          ClipPolygon& polygon) noexcept {
    int best_axis = 0;
    float best = std::numeric_limits<float>::max();
    bool positive = false;
    for (int axis = 0; axis < 3; ++axis) {
        const float d = dot(axis_of(box.basis, axis), reference_normal);
        if (d < best) {
            best = d;
            best_axis = axis;
            positive = true;
        }
        if (-d < best) {
            best = -d;
            best_axis = axis;
            positive = false;
        }
    }
    const int u_axis = (best_axis + 1) % 3;
    const int v_axis = (best_axis + 2) % 3;
    const Vec3 n = axis_of(box.basis, best_axis) * (positive ? 1.0F : -1.0F);
    const Vec3 u = axis_of(box.basis, u_axis);
    const Vec3 v = axis_of(box.basis, v_axis);
    const float hn = extent_of(box.half_extents, best_axis);
    const float hu = extent_of(box.half_extents, u_axis);
    const float hv = extent_of(box.half_extents, v_axis);
    const Vec3 face_center = box.center + n * hn;

    const std::array<std::pair<float, float>, 4> corners{
        std::pair{1.0F, 1.0F}, std::pair{-1.0F, 1.0F}, std::pair{-1.0F, -1.0F},
        std::pair{1.0F, -1.0F}};
    for (std::size_t i = 0; i < 4; ++i) {
        const float su = corners[i].first;
        const float sv = corners[i].second;
        polygon[i].point = face_center + u * (su * hu) + v * (sv * hv);
        polygon[i].id = vertex_id(best_axis, positive, u_axis, su > 0.0F,
                                  v_axis, sv > 0.0F);
        polygon[i].edge = static_cast<std::uint32_t>(i);
    }
    return 4;
}

struct ClipPlane {
    Vec3 normal{};
    float offset{};
    std::uint32_t index{};
};

std::size_t clip_polygon(const ClipPolygon& input, std::size_t count,
                         const ClipPlane& plane, ClipPolygon& output) noexcept {
    const std::uint32_t plane_index = plane.index;
    std::size_t out = 0;
    for (std::size_t i = 0; i < count; ++i) {
        const ClipVertex& current = input[i];
        const ClipVertex& next = input[(i + 1) % count];
        const float d_current = dot(current.point, plane.normal) - plane.offset;
        const float d_next = dot(next.point, plane.normal) - plane.offset;
        if (d_current <= 0.0F) {
            if (out < output.size()) {
                output[out++] = current;
            }
        }
        if ((d_current < 0.0F && d_next > 0.0F) ||
            (d_current > 0.0F && d_next < 0.0F)) {
            const float t = d_current / (d_current - d_next);
            ClipVertex vertex{};
            vertex.point = current.point + (next.point - current.point) * t;
            const bool leaving = d_current < 0.0F;
            if (current.edge < 4) {
                vertex.id = 8U + current.edge * 4U + plane_index;
            } else {
                vertex.id = 24U + (current.edge - 4U) * 4U + plane_index;
            }
            vertex.edge = leaving ? 4U + plane_index : current.edge;
            if (out < output.size()) {
                output[out++] = vertex;
            }
        }
    }
    return out;
}

struct ReferenceFace {
    const BoxPose* reference{};
    const BoxPose* incident{};
    int axis{};
    bool positive{};
    std::uint32_t flag{};
};

std::size_t face_candidates(const ReferenceFace& face,
                            float speculative_distance,
                            std::array<Candidate, 16>& candidates,
                            Vec3& reference_normal) noexcept {
    const BoxPose& reference = *face.reference;
    const BoxPose& incident = *face.incident;
    const int reference_axis = face.axis;
    const bool reference_positive = face.positive;
    const std::uint32_t flag = face.flag;
    reference_normal = axis_of(reference.basis, reference_axis) *
                       (reference_positive ? 1.0F : -1.0F);
    const int u_axis = (reference_axis + 1) % 3;
    const int v_axis = (reference_axis + 2) % 3;
    const Vec3 u = axis_of(reference.basis, u_axis);
    const Vec3 v = axis_of(reference.basis, v_axis);
    const float hn = extent_of(reference.half_extents, reference_axis);
    const float hu = extent_of(reference.half_extents, u_axis);
    const float hv = extent_of(reference.half_extents, v_axis);

    ClipPolygon buffer_a{};
    ClipPolygon buffer_b{};
    std::size_t count = incident_face(incident, reference_normal, buffer_a);
    const float cu = dot(reference.center, u);
    const float cv = dot(reference.center, v);
    count = clip_polygon(buffer_a, count, ClipPlane{u, cu + hu, 0}, buffer_b);
    count = clip_polygon(buffer_b, count, ClipPlane{-u, -cu + hu, 1}, buffer_a);
    count = clip_polygon(buffer_a, count, ClipPlane{v, cv + hv, 2}, buffer_b);
    count = clip_polygon(buffer_b, count, ClipPlane{-v, -cv + hv, 3}, buffer_a);

    const float face_offset = dot(reference.center, reference_normal) + hn;
    const std::uint32_t face_bits =
        static_cast<std::uint32_t>(reference_axis * 2 +
                                   (reference_positive ? 0 : 1))
        << 16U;
    std::size_t out = 0;
    for (std::size_t i = 0; i < count; ++i) {
        const float separation =
            dot(buffer_a[i].point, reference_normal) - face_offset;
        if (separation >= speculative_distance) {
            continue;
        }
        Candidate& candidate = candidates[out++];
        candidate.point =
            buffer_a[i].point - reference_normal * (0.5F * separation);
        candidate.separation = separation;
        candidate.feature_id = flag | face_bits | buffer_a[i].id;
    }
    return out;
}

void reduce_candidates(std::array<Candidate, 16>& candidates, std::size_t count,
                       Vec3 normal, float speculative_distance,
                       Manifold& manifold) noexcept {
    const auto emit = [&](const Candidate& candidate) {
        ManifoldPoint& point = manifold.points[manifold.point_count++];
        point.point = candidate.point;
        point.separation = candidate.separation;
        point.feature_id = candidate.feature_id;
    };

    if (count <= max_manifold_points) {
        for (std::size_t i = 0; i < count; ++i) {
            emit(candidates[i]);
        }
        return;
    }

    const auto take = [&](std::size_t index) {
        const Candidate chosen = candidates[index];
        candidates[index] = candidates[count - 1];
        --count;
        return chosen;
    };

    const Vec3 perp = perpendicular(normal);
    std::size_t best_index = 0;
    float best_score = -std::numeric_limits<float>::max();
    for (std::size_t i = 0; i < count; ++i) {
        const float score =
            -candidates[i].separation + dot(perp, candidates[i].point);
        if (reduction_bias * score > best_score) {
            best_score = score;
            best_index = i;
        }
    }
    const Candidate a = take(best_index);

    best_index = 0;
    best_score = -std::numeric_limits<float>::max();
    for (std::size_t i = 0; i < count; ++i) {
        const Vec3 d = candidates[i].point - a.point;
        const Vec3 tangential = d - normal * dot(d, normal);
        const float depth = std::max(0.0F, -candidates[i].separation);
        const float score = dot(tangential, tangential) + 4.0F * depth * depth;
        if (reduction_bias * score > best_score) {
            best_score = score;
            best_index = i;
        }
    }
    const Candidate b = take(best_index);

    const float tolerance_sq = speculative_distance * speculative_distance;
    best_index = count;
    best_score = tolerance_sq;
    for (std::size_t i = 0; i < count; ++i) {
        const Vec3 area =
            cross(b.point - a.point, candidates[i].point - a.point);
        const float score = std::fabs(dot(area, normal));
        if (reduction_bias * score > best_score) {
            best_score = score;
            best_index = i;
        }
    }
    if (best_index == count) {
        emit(a);
        emit(b);
        return;
    }
    const Candidate c = take(best_index);
    const float orientation =
        dot(cross(b.point - a.point, c.point - a.point), normal) >= 0.0F
            ? 1.0F
            : -1.0F;

    best_index = count;
    best_score = tolerance_sq;
    for (std::size_t i = 0; i < count; ++i) {
        const Vec3 p = candidates[i].point;
        const float area_ab =
            -orientation * dot(cross(b.point - a.point, p - a.point), normal);
        const float area_bc =
            -orientation * dot(cross(c.point - b.point, p - b.point), normal);
        const float area_ca =
            -orientation * dot(cross(a.point - c.point, p - c.point), normal);
        const float score = std::max({area_ab, area_bc, area_ca});
        if (reduction_bias * score > best_score) {
            best_score = score;
            best_index = i;
        }
    }
    emit(a);
    emit(b);
    emit(c);
    if (best_index < count) {
        emit(candidates[best_index]);
    }
}

struct EdgeSegment {
    Vec3 center{};
    Vec3 direction{};
    float half_length{};
};

[[nodiscard]] EdgeSegment support_edge(const BoxPose& box, int axis,
                                       Vec3 direction) noexcept {
    EdgeSegment edge{};
    edge.center = box.center;
    for (int k = 0; k < 3; ++k) {
        if (k == axis) {
            continue;
        }
        const Vec3 a = axis_of(box.basis, k);
        const float sign = dot(a, direction) >= 0.0F ? 1.0F : -1.0F;
        edge.center = edge.center + a * (sign * extent_of(box.half_extents, k));
    }
    edge.direction = axis_of(box.basis, axis);
    edge.half_length = extent_of(box.half_extents, axis);
    return edge;
}

void closest_points(const EdgeSegment& a, const EdgeSegment& b, Vec3& pa,
                    Vec3& pb) noexcept {
    const Vec3 r = a.center - b.center;
    const float dd = dot(a.direction, b.direction);
    const float ra = dot(a.direction, r);
    const float rb = dot(b.direction, r);
    const float denominator = 1.0F - dd * dd;
    float s = 0.0F;
    if (denominator > 1e-6F) {
        s = std::clamp((dd * rb - ra) / denominator, -a.half_length,
                       a.half_length);
    }
    float t = std::clamp(dd * s + rb, -b.half_length, b.half_length);
    s = std::clamp(dd * t - ra, -a.half_length, a.half_length);
    pa = a.center + a.direction * s;
    pb = b.center + b.direction * t;
}

void warm_start(const Manifold& previous, Manifold& manifold) noexcept {
    for (std::uint32_t i = 0; i < manifold.point_count; ++i) {
        ManifoldPoint& point = manifold.points[i];
        for (std::uint32_t j = 0; j < previous.point_count; ++j) {
            const ManifoldPoint& old = previous.points[j];
            if (old.feature_id == point.feature_id) {
                point.normal_impulse = old.normal_impulse;
                point.persisted = true;
                break;
            }
        }
    }
}

} // namespace

Aabb box_aabb(const BoxPose& box) noexcept {
    const Vec3 extent = abs(box.basis.x) * box.half_extents.x +
                        abs(box.basis.y) * box.half_extents.y +
                        abs(box.basis.z) * box.half_extents.z;
    return {box.center - extent, box.center + extent};
}

BoxSeparation box_separation(const BoxPose& a, const BoxPose& b) noexcept {
    const Vec3 d = b.center - a.center;
    BoxSeparation best{};
    best.distance = -std::numeric_limits<float>::max();
    for (int i = 0; i < 6; ++i) {
        const Vec3 n = i < 3 ? axis_of(a.basis, i) : axis_of(b.basis, i - 3);
        const float s = separation_along(a, b, n);
        if (s > best.distance) {
            best.distance = s;
            best.axis = dot(n, d) >= 0.0F ? n : -n;
        }
    }
    for (int i = 0; i < 3; ++i) {
        for (int j = 0; j < 3; ++j) {
            Vec3 n = cross(axis_of(a.basis, i), axis_of(b.basis, j));
            const float length_sq = dot(n, n);
            if (length_sq < parallel_edge_tolerance * parallel_edge_tolerance) {
                continue;
            }
            n = n / std::sqrt(length_sq);
            const float s = separation_along(a, b, n);
            if (s > best.distance) {
                best.distance = s;
                best.axis = dot(n, d) >= 0.0F ? n : -n;
            }
        }
    }
    return best;
}

void collide_boxes(const BoxPose& a, const BoxPose& b,
                   const CollisionTolerances& tolerances,
                   Manifold& manifold) noexcept {
    const Manifold previous = manifold;
    manifold.point_count = 0;
    for (ManifoldPoint& point : manifold.points) {
        point = ManifoldPoint{};
    }
    const float speculative = tolerances.speculative_distance;

    if (dot(previous.separating_axis, previous.separating_axis) > 0.5F) {
        if (separation_along(a, b, previous.separating_axis) > speculative) {
            manifold.normal = previous.separating_axis;
            return;
        }
    }

    const Vec3 d = b.center - a.center;
    int best_face = -1;
    float best_face_separation = -std::numeric_limits<float>::max();
    for (int i = 0; i < 6; ++i) {
        const Vec3 n = i < 3 ? axis_of(a.basis, i) : axis_of(b.basis, i - 3);
        const float s = separation_along(a, b, n);
        if (s > speculative) {
            manifold.separating_axis = n;
            manifold.normal = n;
            return;
        }
        if (s > best_face_separation) {
            best_face_separation = s;
            best_face = i;
        }
    }

    int best_edge_a = -1;
    int best_edge_b = -1;
    Vec3 best_edge_axis{};
    float best_edge_separation = -std::numeric_limits<float>::max();
    for (int i = 0; i < 3; ++i) {
        for (int j = 0; j < 3; ++j) {
            Vec3 n = cross(axis_of(a.basis, i), axis_of(b.basis, j));
            const float length_sq = dot(n, n);
            if (length_sq < parallel_edge_tolerance * parallel_edge_tolerance) {
                continue;
            }
            n = n / std::sqrt(length_sq);
            const float s = separation_along(a, b, n);
            if (s > speculative) {
                manifold.separating_axis = n;
                manifold.normal = n;
                return;
            }
            if (s > best_edge_separation) {
                best_edge_separation = s;
                best_edge_a = i;
                best_edge_b = j;
                best_edge_axis = dot(n, d) >= 0.0F ? n : -n;
            }
        }
    }

    Vec3 normal{};
    if (best_edge_a >= 0 &&
        best_edge_separation > best_face_separation + tolerances.linear_slop) {
        normal = best_edge_axis;
        const EdgeSegment edge_a = support_edge(a, best_edge_a, normal);
        const EdgeSegment edge_b = support_edge(b, best_edge_b, -normal);
        Vec3 pa{};
        Vec3 pb{};
        closest_points(edge_a, edge_b, pa, pb);
        ManifoldPoint& point = manifold.points[0];
        point.point = (pa + pb) * 0.5F;
        point.separation = dot(pb - pa, normal);
        point.feature_id = edge_contact_flag |
                           (static_cast<std::uint32_t>(best_edge_a) << 8U) |
                           static_cast<std::uint32_t>(best_edge_b);
        manifold.point_count = 1;
    } else {
        std::array<Candidate, 16> candidates{};
        std::size_t count = 0;
        Vec3 reference_normal{};
        if (best_face < 3) {
            const bool positive = dot(axis_of(a.basis, best_face), d) >= 0.0F;
            count =
                face_candidates(ReferenceFace{&a, &b, best_face, positive, 0U},
                                speculative, candidates, reference_normal);
            normal = reference_normal;
        } else {
            const int axis = best_face - 3;
            const bool positive = dot(axis_of(b.basis, axis), d) <= 0.0F;
            count = face_candidates(
                ReferenceFace{&b, &a, axis, positive, reference_b_flag},
                speculative, candidates, reference_normal);
            normal = -reference_normal;
        }
        if (count == 0) {
            manifold.separating_axis = normal;
            manifold.normal = normal;
            return;
        }
        reduce_candidates(candidates, count, normal, speculative, manifold);
    }

    manifold.normal = normal;
    manifold.separating_axis = normal;
    warm_start(previous, manifold);
}

Softness make_softness(const SoftnessParams& params) noexcept {
    const float h = params.h;
    if (params.hertz <= 0.0F) {
        return Softness{0.0F, 1.0F, 0.0F};
    }
    const float omega = 2.0F * std::numbers::pi_v<float> * params.hertz;
    const float a1 = 2.0F * params.damping_ratio + h * omega;
    const float a2 = h * omega * a1;
    const float a3 = 1.0F / (1.0F + a2);
    return Softness{omega / a1, a2 * a3, a3};
}

} // namespace voxel
