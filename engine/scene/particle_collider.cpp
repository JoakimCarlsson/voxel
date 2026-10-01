#include "scene/particle_collider.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <limits>

namespace voxel {
namespace {

/**
 * @brief Computes the world-space bounds of a grid by transforming its corners.
 * @param grid Grid to measure.
 * @return Axis-aligned bounds in world space.
 */
[[nodiscard]] Aabb world_bounds(const VoxelGrid& grid) noexcept {
    const GridDims dims = grid.dims();
    const float size = VoxelGrid::voxel_size_meters;
    const Vec3 extent{static_cast<float>(dims.x) * size,
                      static_cast<float>(dims.y) * size,
                      static_cast<float>(dims.z) * size};
    const Transform& transform = grid.transform();
    Aabb bounds{transform.origin, transform.origin};
    for (std::uint32_t corner = 1; corner < 8; ++corner) {
        const Vec3 local{(corner & 1U) != 0 ? extent.x : 0.0F,
                         (corner & 2U) != 0 ? extent.y : 0.0F,
                         (corner & 4U) != 0 ? extent.z : 0.0F};
        const Vec3 point = transform_point(transform, local);
        bounds = merge(bounds, Aabb{point, point});
    }
    return bounds;
}

/**
 * @brief Selects a vector component by axis index.
 * @param value Vector to read.
 * @param axis 0 for x, 1 for y, otherwise z.
 */
[[nodiscard]] float component(Vec3 value, int axis) noexcept {
    return axis == 0 ? value.x : (axis == 1 ? value.y : value.z);
}

/**
 * @brief Returns whether a grid cell holds a solid material.
 * @param grid Grid to read.
 * @param cell Cell coordinates, which must be inside the grid.
 */
[[nodiscard]] bool solid(const VoxelGrid& grid, std::array<int, 3> cell) {
    return material_is_solid(
        grid.at(VoxelCoord{static_cast<std::uint32_t>(cell[0]),
                           static_cast<std::uint32_t>(cell[1]),
                           static_cast<std::uint32_t>(cell[2])}));
}

} // namespace

void GridParticleCollider::clear() noexcept {
    entries_.clear();
}

void GridParticleCollider::add(const VoxelGrid& grid) {
    entries_.push_back(
        Entry{&grid, world_bounds(grid), inverse(grid.transform().basis)});
}

bool GridParticleCollider::empty() const noexcept {
    return entries_.empty();
}

std::optional<ParticleContact>
GridParticleCollider::sweep_grid(const Entry& entry, Vec3 from, Vec3 to,
                                 float& best) {
    const VoxelGrid& grid = *entry.grid;
    const float scale = 1.0F / VoxelGrid::voxel_size_meters;
    const Vec3 origin = grid.transform().origin;
    const Vec3 start = (entry.inverse * (from - origin)) * scale;
    const Vec3 end = (entry.inverse * (to - origin)) * scale;
    const Vec3 delta = end - start;
    const GridDims dims = grid.dims();
    const std::array<float, 3> bounds{static_cast<float>(dims.x),
                                      static_cast<float>(dims.y),
                                      static_cast<float>(dims.z)};

    float t_enter = 0.0F;
    float t_exit = 1.0F;
    int enter_axis = -1;
    for (int axis = 0; axis < 3; ++axis) {
        const float s = component(start, axis);
        const float d = component(delta, axis);
        if (std::abs(d) < 1e-9F) {
            if (s < 0.0F || s >= bounds[axis]) {
                return std::nullopt;
            }
            continue;
        }
        float near = (0.0F - s) / d;
        float far = (bounds[axis] - s) / d;
        if (near > far) {
            std::swap(near, far);
        }
        if (near > t_enter) {
            t_enter = near;
            enter_axis = axis;
        }
        t_exit = std::min(t_exit, far);
    }
    if (t_enter > t_exit || t_enter >= best) {
        return std::nullopt;
    }

    std::array<int, 3> cell{};
    std::array<int, 3> step{};
    std::array<float, 3> t_next{};
    std::array<float, 3> t_delta{};
    for (int axis = 0; axis < 3; ++axis) {
        const float s = component(start, axis);
        const float d = component(delta, axis);
        const float at = s + (d * t_enter);
        cell[axis] = std::clamp(static_cast<int>(std::floor(at)), 0,
                                static_cast<int>(bounds[axis]) - 1);
        if (d > 0.0F) {
            step[axis] = 1;
            t_delta[axis] = 1.0F / d;
            t_next[axis] = (static_cast<float>(cell[axis] + 1) - s) / d;
        } else if (d < 0.0F) {
            step[axis] = -1;
            t_delta[axis] = -1.0F / d;
            t_next[axis] = (static_cast<float>(cell[axis]) - s) / d;
        } else {
            step[axis] = 0;
            t_delta[axis] = std::numeric_limits<float>::infinity();
            t_next[axis] = std::numeric_limits<float>::infinity();
        }
    }

    const Basis to_world_normal = transposed(entry.inverse);
    const auto contact_at = [&](float t, int axis) {
        Vec3 local{};
        if (axis < 0) {
            local = -delta;
        } else {
            const float sign = component(delta, axis) > 0.0F ? -1.0F : 1.0F;
            local = axis == 0   ? Vec3{sign, 0.0F, 0.0F}
                    : axis == 1 ? Vec3{0.0F, sign, 0.0F}
                                : Vec3{0.0F, 0.0F, sign};
        }
        Vec3 normal = to_world_normal * local;
        const float size = length(normal);
        normal = size > 1e-9F ? normal / size : Vec3{0.0F, 1.0F, 0.0F};
        best = t;
        return ParticleContact{lerp(from, to, t), normal};
    };

    float t = t_enter;
    int axis_crossed = enter_axis;
    const int limit = static_cast<int>(bounds[0] + bounds[1] + bounds[2]) + 3;
    for (int iteration = 0; iteration < limit; ++iteration) {
        if (t > t_exit || t >= best) {
            return std::nullopt;
        }
        if (solid(grid, cell)) {
            return contact_at(t, axis_crossed);
        }
        int axis = 0;
        if (t_next[1] < t_next[axis]) {
            axis = 1;
        }
        if (t_next[2] < t_next[axis]) {
            axis = 2;
        }
        t = t_next[axis];
        t_next[axis] += t_delta[axis];
        cell[axis] += step[axis];
        axis_crossed = axis;
        if (cell[axis] < 0 || cell[axis] >= static_cast<int>(bounds[axis])) {
            return std::nullopt;
        }
    }
    return std::nullopt;
}

std::optional<ParticleContact> GridParticleCollider::sweep(Vec3 from,
                                                           Vec3 to) const {
    const Aabb segment{min(from, to), max(from, to)};
    float best = std::numeric_limits<float>::infinity();
    std::optional<ParticleContact> closest;
    for (const Entry& entry : entries_) {
        if (!overlaps(entry.bounds, segment)) {
            continue;
        }
        if (std::optional<ParticleContact> contact =
                sweep_grid(entry, from, to, best);
            contact.has_value()) {
            closest = contact;
        }
    }
    return closest;
}

} // namespace voxel
