#include "physics/physics_debug.hpp"

#include "physics/physics_world_impl.hpp"

#include <algorithm>
#include <array>
#include <limits>

namespace voxel {

namespace {

constexpr Color static_color{0.22F, 0.22F, 0.26F};
constexpr Color awake_color{0.30F, 0.85F, 0.35F};
constexpr Color sleeping_color{0.55F, 0.58F, 0.62F};
constexpr Color bounds_color{0.85F, 0.70F, 0.20F};
constexpr Color island_bounds_color{1.0F, 0.35F, 0.12F};
constexpr Color contact_new_color{0.55F, 1.0F, 0.20F};
constexpr Color contact_touching_color{0.62F, 0.80F, 1.0F};
constexpr Color contact_speculative_color{0.18F, 0.38F, 1.0F};
constexpr Color contact_far_color{0.05F, 0.12F, 0.45F};
constexpr Color contact_normal_color{0.80F, 0.80F, 0.85F};

constexpr float contact_cross_size = 0.02F;
constexpr float contact_new_cross_size = 0.04F;
constexpr float contact_normal_length = 0.15F;
constexpr float center_axis_length = 0.12F;
constexpr float sleep_cross_size = 0.05F;
constexpr std::size_t sleep_bucket_count = 4;

using RigidBodies = SlotMap<RigidBody, RigidBodyTag>;
using StaticBodies = SlotMap<StaticBody, StaticBodyTag>;
using ProxyTable = std::vector<BodyProxies>;

[[nodiscard]] Color sleep_heat(float ratio) noexcept {
    constexpr std::array<Color, sleep_bucket_count> colors{
        Color{0.10F, 0.30F, 1.0F}, Color{0.30F, 0.70F, 1.0F},
        Color{1.0F, 0.55F, 0.10F}, Color{1.0F, 0.15F, 0.10F}};
    const float clamped =
        std::clamp(ratio, 0.0F, static_cast<float>(sleep_bucket_count - 1));
    return colors[static_cast<std::size_t>(clamped)];
}

[[nodiscard]] Color body_color(const RigidBody& body,
                               DebugColorMode mode) noexcept {
    if (body.sleeping()) {
        return sleeping_color;
    }
    if (mode == DebugColorMode::Island) {
        return hue_color(body.island());
    }
    return awake_color;
}

[[nodiscard]] Color point_color(const ManifoldPoint& point,
                                float speculative) noexcept {
    if (!point.persisted) {
        return contact_new_color;
    }
    if (point.separation > speculative) {
        return contact_far_color;
    }
    if (point.separation > 0.0F) {
        return contact_speculative_color;
    }
    return contact_touching_color;
}

void draw_shapes(const Transform& transform, std::span<const BoxShape> shapes,
                 Color color, DebugLines& lines) {
    for (const BoxShape& shape : shapes) {
        const BoxPose pose = world_pose(transform, shape);
        lines.box(Transform{pose.basis, pose.center}, pose.half_extents, color);
    }
}

void draw_proxy_bounds(const BroadPhase& broad_phase, const ProxyTable& table,
                       std::uint32_t index, DebugLines& lines) {
    if (index >= table.size()) {
        return;
    }
    for (const BroadPhase::ProxyId proxy : table[index].proxies) {
        lines.bounds(broad_phase.fat_aabb(proxy), bounds_color);
    }
}

void draw_contacts(std::span<const Contact> contacts, float speculative,
                   bool with_normals, DebugLines& lines) {
    for (const Contact& contact : contacts) {
        if (!contact.touching) {
            continue;
        }
        const Manifold& manifold = contact.manifold;
        for (std::uint32_t i = 0; i < manifold.point_count; ++i) {
            const ManifoldPoint& point = manifold.points[i];
            const float size =
                point.persisted ? contact_cross_size : contact_new_cross_size;
            lines.cross(point.point, size, point_color(point, speculative));
            if (with_normals) {
                const Vec3 tip =
                    point.point + manifold.normal * contact_normal_length;
                lines.line(DebugSegment{point.point, tip},
                           contact_normal_color);
            }
        }
    }
}

void draw_island_bounds(const RigidBodies& bodies, const ProxyTable& table,
                        const BroadPhase& broad_phase, DebugLines& lines) {
    const std::size_t count = table.size();
    if (count == 0) {
        return;
    }
    std::vector<Aabb> islands(count);
    std::vector<bool> used(count, false);

    for (const RigidBodyHandle handle : bodies.handles()) {
        const RigidBody& body = bodies.at(handle);
        const std::uint32_t island = body.island();
        if (!body.simulated() || island >= count || handle.index >= count) {
            continue;
        }
        for (const BroadPhase::ProxyId proxy : table[handle.index].proxies) {
            const Aabb bounds = broad_phase.fat_aabb(proxy);
            islands[island] =
                used[island] ? merge(islands[island], bounds) : bounds;
            used[island] = true;
        }
    }
    for (std::size_t i = 0; i < count; ++i) {
        if (used[i]) {
            lines.bounds(islands[i], island_bounds_color);
        }
    }
}

} // namespace

void build_physics_debug_lines(const PhysicsWorld& world, DebugLines& lines) {
    const auto& impl = PhysicsWorldInternal::of(world);
    const PhysicsDebug& debug = impl.debug;

    if (debug.draw_colliders) {
        for (const StaticBodyHandle handle : impl.static_bodies.handles()) {
            const StaticBody& body = impl.static_bodies.at(handle);
            if (!body.simulated()) {
                continue;
            }
            draw_shapes(body.transform(), body.boxes(), static_color, lines);
        }
        for (const RigidBodyHandle handle : impl.rigid_bodies.handles()) {
            const RigidBody& body = impl.rigid_bodies.at(handle);
            if (!body.simulated()) {
                continue;
            }
            draw_shapes(body.transform(), body.boxes(),
                        body_color(body, debug.color_mode), lines);
        }
    }

    if (debug.draw_bounds) {
        for (const StaticBodyHandle handle : impl.static_bodies.handles()) {
            draw_proxy_bounds(impl.broad_phase, impl.static_proxies,
                              handle.index, lines);
        }
        for (const RigidBodyHandle handle : impl.rigid_bodies.handles()) {
            draw_proxy_bounds(impl.broad_phase, impl.rigid_proxies,
                              handle.index, lines);
        }
    }

    if (debug.draw_island_bounds) {
        draw_island_bounds(impl.rigid_bodies, impl.rigid_proxies,
                           impl.broad_phase, lines);
    }

    if (debug.draw_contacts) {
        draw_contacts(impl.contacts, impl.speculative_distance(),
                      debug.draw_contact_normals, lines);
    }

    if (debug.draw_centers_of_mass) {
        for (const RigidBodyHandle handle : impl.rigid_bodies.handles()) {
            const RigidBody& body = impl.rigid_bodies.at(handle);
            if (!body.simulated()) {
                continue;
            }
            lines.axes(
                Transform{body.transform().basis, body.world_center_of_mass()},
                center_axis_length);
        }
    }

    if (debug.draw_sleep) {
        const float threshold = impl.settings.sleep_velocity_threshold;
        for (const RigidBodyHandle handle : impl.rigid_bodies.handles()) {
            const RigidBody& body = impl.rigid_bodies.at(handle);
            if (!body.simulated()) {
                continue;
            }
            const float ratio =
                threshold > 0.0F ? body.sleep_velocity() / threshold : 0.0F;
            lines.cross(body.world_center_of_mass(), sleep_cross_size,
                        sleep_heat(ratio));
        }
    }
}

} // namespace voxel
