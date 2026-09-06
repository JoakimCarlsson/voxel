#include "physics/contact_solver.hpp"

#include "physics/body_access.hpp"

#include <algorithm>
#include <cmath>

namespace voxel {

namespace {

struct BodyView {
    Vec3 velocity{};
    Vec3 angular_velocity{};
    float inverse_mass{};
    Basis inverse_inertia{Basis{} * 0.0F};
    Vec3 center{};
    BodyDelta delta{};
};

struct Anchors {
    Vec3 a{};
    Vec3 b{};
};

[[nodiscard]] Anchors anchors_of(const ManifoldPoint& point) noexcept {
    return Anchors{point.anchor_a, point.anchor_b};
}

[[nodiscard]] BodyView view_of(RigidBody* body,
                               const BodyDelta* delta) noexcept {
    BodyView view{};
    if (body == nullptr) {
        return view;
    }
    view.velocity = body->linear_velocity();
    view.angular_velocity = body->angular_velocity();
    view.inverse_mass = body->inverse_mass();
    view.inverse_inertia = body->inverse_inertia_world();
    view.center = body->world_center_of_mass();
    if (delta != nullptr) {
        view.delta = *delta;
    }
    return view;
}

void store(RigidBody* body, const BodyView& view) noexcept {
    if (body == nullptr) {
        return;
    }
    PhysicsWorldAccess::linear_velocity(*body) = view.velocity;
    PhysicsWorldAccess::angular_velocity(*body) = view.angular_velocity;
}

[[nodiscard]] Vec3 perpendicular(Vec3 n) noexcept {
    if (std::fabs(n.x) > 0.57735F) {
        return normalize(Vec3{n.y, -n.x, 0.0F});
    }
    return normalize(Vec3{0.0F, n.z, -n.y});
}

[[nodiscard]] float effective_mass(const BodyView& a, const BodyView& b,
                                   const Anchors& r, Vec3 direction) noexcept {
    const Vec3 rna = cross(r.a, direction);
    const Vec3 rnb = cross(r.b, direction);
    const float k = a.inverse_mass + b.inverse_mass +
                    dot(rna, a.inverse_inertia * rna) +
                    dot(rnb, b.inverse_inertia * rnb);
    return k > 0.0F ? 1.0F / k : 0.0F;
}

void apply(BodyView& a, BodyView& b, const Anchors& r, Vec3 impulse) noexcept {
    a.velocity = a.velocity - impulse * a.inverse_mass;
    a.angular_velocity =
        a.angular_velocity - a.inverse_inertia * cross(r.a, impulse);
    b.velocity = b.velocity + impulse * b.inverse_mass;
    b.angular_velocity =
        b.angular_velocity + b.inverse_inertia * cross(r.b, impulse);
}

[[nodiscard]] float relative_velocity_along(const BodyView& a,
                                            const BodyView& b, const Anchors& r,
                                            Vec3 direction) noexcept {
    const Vec3 va = a.velocity + cross(a.angular_velocity, r.a);
    const Vec3 vb = b.velocity + cross(b.angular_velocity, r.b);
    return dot(vb - va, direction);
}

} // namespace

void prepare_contact(Contact& contact, const ContactBodies& bodies,
                     const SolverContext& context) noexcept {
    const BodyView a = view_of(bodies.a, nullptr);
    const BodyView b = view_of(bodies.b, nullptr);
    Manifold& manifold = contact.manifold;
    const Vec3 n = manifold.normal;
    contact.tangents[0] = perpendicular(n);
    contact.tangents[1] = cross(contact.tangents[0], n);
    contact.softness = bodies.b == nullptr ? context.static_softness
                                           : context.contact_softness;

    for (std::uint32_t i = 0; i < manifold.point_count; ++i) {
        ManifoldPoint& point = manifold.points[i];
        point.anchor_a = point.point - a.center;
        point.anchor_b = point.point - b.center;
        point.base_separation =
            point.separation - dot(point.anchor_b - point.anchor_a, n);
        const Anchors r = anchors_of(point);
        point.normal_mass = effective_mass(a, b, r, n);
        point.tangent_mass[0] = effective_mass(a, b, r, contact.tangents[0]);
        point.tangent_mass[1] = effective_mass(a, b, r, contact.tangents[1]);
        point.relative_velocity = relative_velocity_along(a, b, r, n);
        point.total_normal_impulse = 0.0F;
    }
}

void warm_start_contact(Contact& contact,
                        const ContactBodies& bodies) noexcept {
    BodyView a = view_of(bodies.a, nullptr);
    BodyView b = view_of(bodies.b, nullptr);
    const Manifold& manifold = contact.manifold;
    for (std::uint32_t i = 0; i < manifold.point_count; ++i) {
        const ManifoldPoint& point = manifold.points[i];
        const Vec3 impulse = manifold.normal * point.normal_impulse +
                             contact.tangents[0] * point.tangent_impulse[0] +
                             contact.tangents[1] * point.tangent_impulse[1];
        apply(a, b, anchors_of(point), impulse);
    }
    store(bodies.a, a);
    store(bodies.b, b);
}

void solve_contact(Contact& contact, const ContactBodies& bodies,
                   const SolverContext& context, bool use_bias) noexcept {
    BodyView a = view_of(bodies.a, bodies.delta_a);
    BodyView b = view_of(bodies.b, bodies.delta_b);
    Manifold& manifold = contact.manifold;
    const Vec3 n = manifold.normal;
    const Vec3 dp = b.delta.position - a.delta.position;
    const Softness& softness = contact.softness;

    for (std::uint32_t i = 0; i < manifold.point_count; ++i) {
        ManifoldPoint& point = manifold.points[i];
        const Vec3 ds = dp + rotate(b.delta.rotation, point.anchor_b) -
                        rotate(a.delta.rotation, point.anchor_a);
        const float s = dot(ds, n) + point.base_separation;

        float bias = 0.0F;
        float mass_scale = 1.0F;
        float impulse_scale = 0.0F;
        if (s > 0.0F) {
            bias = s * context.inv_h;
        } else if (use_bias) {
            bias = std::max(softness.mass_scale * softness.bias_rate * s,
                            -context.push_out_speed);
            mass_scale = softness.mass_scale;
            impulse_scale = softness.impulse_scale;
        }

        const Anchors r = anchors_of(point);
        const float vn = relative_velocity_along(a, b, r, n);
        float delta_impulse = -point.normal_mass * (mass_scale * vn + bias) -
                              impulse_scale * point.normal_impulse;
        const float new_impulse =
            std::max(point.normal_impulse + delta_impulse, 0.0F);
        delta_impulse = new_impulse - point.normal_impulse;
        point.normal_impulse = new_impulse;
        point.total_normal_impulse += new_impulse;
        apply(a, b, r, n * delta_impulse);
    }

    if (!use_bias) {
        for (std::uint32_t i = 0; i < manifold.point_count; ++i) {
            ManifoldPoint& point = manifold.points[i];
            const float max_friction = contact.friction * point.normal_impulse;
            const Anchors r = anchors_of(point);
            for (std::size_t t = 0; t < 2; ++t) {
                const Vec3 tangent = contact.tangents[t];
                const float vt = relative_velocity_along(a, b, r, tangent);
                float delta_impulse = -point.tangent_mass[t] * vt;
                const float new_impulse =
                    std::clamp(point.tangent_impulse[t] + delta_impulse,
                               -max_friction, max_friction);
                delta_impulse = new_impulse - point.tangent_impulse[t];
                point.tangent_impulse[t] = new_impulse;
                apply(a, b, r, tangent * delta_impulse);
            }
        }
    }

    store(bodies.a, a);
    store(bodies.b, b);
}

void apply_restitution(Contact& contact, const ContactBodies& bodies,
                       const SolverContext& context) noexcept {
    if (contact.restitution <= 0.0F) {
        return;
    }
    BodyView a = view_of(bodies.a, nullptr);
    BodyView b = view_of(bodies.b, nullptr);
    Manifold& manifold = contact.manifold;
    const Vec3 n = manifold.normal;
    for (std::uint32_t i = 0; i < manifold.point_count; ++i) {
        ManifoldPoint& point = manifold.points[i];
        if (point.relative_velocity > -context.restitution_threshold ||
            point.total_normal_impulse == 0.0F) {
            continue;
        }
        const Anchors r = anchors_of(point);
        const float vn = relative_velocity_along(a, b, r, n);
        float impulse = -point.normal_mass *
                        (vn + contact.restitution * point.relative_velocity);
        const float new_impulse =
            std::max(point.normal_impulse + impulse, 0.0F);
        impulse = new_impulse - point.normal_impulse;
        point.normal_impulse = new_impulse;
        point.total_normal_impulse += new_impulse;
        apply(a, b, r, n * impulse);
    }
    store(bodies.a, a);
    store(bodies.b, b);
}

} // namespace voxel
