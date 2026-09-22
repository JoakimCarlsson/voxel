#include "physics/contact_solver.hpp"

#include "physics/body_access.hpp"

#include <algorithm>
#include <cmath>

namespace voxel {

namespace {

constexpr float speculative_scale = 4.0F;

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

[[nodiscard]] BodyView
view_of(RigidBody* body, const BodyDelta* delta,
        const KinematicMotion* motion = nullptr) noexcept {
    BodyView view{};
    if (body == nullptr) {
        if (motion != nullptr) {
            view.velocity = motion->velocity;
            view.angular_velocity = motion->angular_velocity;
            view.center = motion->center;
        }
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

void apply_angular(BodyView& a, BodyView& b, Vec3 impulse) noexcept {
    a.angular_velocity = a.angular_velocity - a.inverse_inertia * impulse;
    b.angular_velocity = b.angular_velocity + b.inverse_inertia * impulse;
}

[[nodiscard]] float relative_velocity_along(const BodyView& a,
                                            const BodyView& b, const Anchors& r,
                                            Vec3 direction) noexcept {
    const Vec3 va = a.velocity + cross(a.angular_velocity, r.a);
    const Vec3 vb = b.velocity + cross(b.angular_velocity, r.b);
    return dot(vb - va, direction);
}

void prepare_friction(Contact& contact, const BodyView& a, const BodyView& b,
                      float speculative) noexcept {
    Manifold& manifold = contact.manifold;
    FrictionConstraint& friction = contact.friction_constraint;
    const Vec3 tangent1 = contact.tangents[0];
    const Vec3 tangent2 = contact.tangents[1];

    Vec3 center_a{};
    Vec3 center_b{};
    float total_weight = 0.0F;
    const float inv_tau = 1.0F / speculative;
    for (std::uint32_t i = 0; i < manifold.point_count; ++i) {
        const ManifoldPoint& point = manifold.points[i];
        const float weight = std::clamp(2.0F - point.separation * inv_tau,
                                        min_friction_weight, 1.0F);
        center_a = center_a + point.anchor_a * weight;
        center_b = center_b + point.anchor_b * weight;
        total_weight += weight;
    }
    const float inv_weight = total_weight > 0.0F ? 1.0F / total_weight : 0.0F;
    friction.anchor_a = center_a * inv_weight;
    friction.anchor_b = center_b * inv_weight;

    for (std::uint32_t i = 0; i < manifold.point_count; ++i) {
        ManifoldPoint& point = manifold.points[i];
        point.lever_arm = length(point.anchor_a - friction.anchor_a);
    }

    const Vec3 rta1 = cross(friction.anchor_a, tangent1);
    const Vec3 rta2 = cross(friction.anchor_a, tangent2);
    const Vec3 rtb1 = cross(friction.anchor_b, tangent1);
    const Vec3 rtb2 = cross(friction.anchor_b, tangent2);
    const float inv_mass = a.inverse_mass + b.inverse_mass;
    SymmetricMatrix2 k{};
    k.xx = inv_mass + dot(rta1, a.inverse_inertia * rta1) +
           dot(rtb1, b.inverse_inertia * rtb1);
    k.yy = inv_mass + dot(rta2, a.inverse_inertia * rta2) +
           dot(rtb2, b.inverse_inertia * rtb2);
    k.xy = dot(rta1, a.inverse_inertia * rta2) +
           dot(rtb1, b.inverse_inertia * rtb2);
    friction.tangent_mass = invert(k);

    const Vec3 normal = manifold.normal;
    const Basis angular = a.inverse_inertia + b.inverse_inertia;
    const float twist = dot(normal, angular * normal);
    friction.twist_mass = twist > 0.0F ? 1.0F / twist : 0.0F;
    friction.rolling_mass =
        contact.rolling_resistance > 0.0F && determinant(angular) > 0.0F
            ? inverse(angular)
            : Basis{} * 0.0F;
}

struct FrictionBudget {
    float normal_impulse{};
    float twist_limit{};
};

void solve_friction(Contact& contact, BodyView& a, BodyView& b,
                    const FrictionBudget& budget) noexcept {
    const float total_normal_impulse = budget.normal_impulse;
    const float total_twist_limit = budget.twist_limit;
    FrictionConstraint& friction = contact.friction_constraint;
    const Anchors r{friction.anchor_a, friction.anchor_b};
    const Vec3 tangent1 = contact.tangents[0];
    const Vec3 tangent2 = contact.tangents[1];
    const float max_friction = contact.friction * total_normal_impulse;

    const float vt1 = relative_velocity_along(a, b, r, tangent1);
    const float vt2 = relative_velocity_along(a, b, r, tangent2);
    const SymmetricMatrix2& mass = friction.tangent_mass;
    const Vec2 delta{-(mass.xx * vt1 + mass.xy * vt2),
                     -(mass.xy * vt1 + mass.yy * vt2)};
    Vec2 total{friction.tangent_impulse.x + delta.x,
               friction.tangent_impulse.y + delta.y};
    const float magnitude = std::sqrt(total.x * total.x + total.y * total.y);
    if (magnitude > max_friction && magnitude > 0.0F) {
        const float scale = max_friction / magnitude;
        total = Vec2{total.x * scale, total.y * scale};
    }
    const Vec3 impulse = tangent1 * (total.x - friction.tangent_impulse.x) +
                         tangent2 * (total.y - friction.tangent_impulse.y);
    friction.tangent_impulse = total;
    apply(a, b, r, impulse);

    const Vec3 normal = contact.manifold.normal;
    const float max_twist = contact.friction * total_twist_limit;
    const float twist_velocity =
        dot(b.angular_velocity - a.angular_velocity, normal);
    float twist = friction.twist_impulse - friction.twist_mass * twist_velocity;
    twist = std::clamp(twist, -max_twist, max_twist);
    const float twist_delta = twist - friction.twist_impulse;
    friction.twist_impulse = twist;
    apply_angular(a, b, normal * twist_delta);

    if (contact.rolling_resistance > 0.0F) {
        const float max_rolling =
            contact.rolling_resistance * total_normal_impulse;
        const Vec3 relative = b.angular_velocity - a.angular_velocity;
        Vec3 rolling =
            friction.rolling_impulse - friction.rolling_mass * relative;
        const float rolling_magnitude = length(rolling);
        if (rolling_magnitude > max_rolling && rolling_magnitude > 0.0F) {
            rolling = rolling * (max_rolling / rolling_magnitude);
        }
        const Vec3 rolling_delta = rolling - friction.rolling_impulse;
        friction.rolling_impulse = rolling;
        apply_angular(a, b, rolling_delta);
    }
}

} // namespace

SymmetricMatrix2 invert(const SymmetricMatrix2& m) noexcept {
    const float determinant = m.xx * m.yy - m.xy * m.xy;
    if (determinant == 0.0F) {
        return SymmetricMatrix2{};
    }
    const float inv = 1.0F / determinant;
    return SymmetricMatrix2{m.yy * inv, -m.xy * inv, m.xx * inv};
}

void prepare_contact(Contact& contact, const ContactBodies& bodies,
                     const SolverContext& context) noexcept {
    const BodyView a = view_of(bodies.a, nullptr);
    const BodyView b = view_of(bodies.b, nullptr, bodies.motion_b);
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
        point.relative_velocity = relative_velocity_along(a, b, r, n);
        point.total_normal_impulse = 0.0F;
        point.peak_normal_impulse = 0.0F;
    }

    prepare_friction(contact, a, b, speculative_scale * context.linear_slop);
}

void warm_start_contact(Contact& contact,
                        const ContactBodies& bodies) noexcept {
    BodyView a = view_of(bodies.a, nullptr);
    BodyView b = view_of(bodies.b, nullptr, bodies.motion_b);
    const Manifold& manifold = contact.manifold;
    for (std::uint32_t i = 0; i < manifold.point_count; ++i) {
        const ManifoldPoint& point = manifold.points[i];
        apply(a, b, anchors_of(point), manifold.normal * point.normal_impulse);
    }

    const FrictionConstraint& friction = contact.friction_constraint;
    const Anchors r{friction.anchor_a, friction.anchor_b};
    const Vec3 tangential = contact.tangents[0] * friction.tangent_impulse.x +
                            contact.tangents[1] * friction.tangent_impulse.y;
    apply(a, b, r, tangential);
    apply_angular(a, b,
                  manifold.normal * friction.twist_impulse +
                      friction.rolling_impulse);

    store(bodies.a, a);
    store(bodies.b, b);
}

namespace {

template <bool use_bias>
void solve_contact_pass(Contact& contact, const ContactBodies& bodies,
                        const SolverContext& context) noexcept {
    BodyView a = view_of(bodies.a, bodies.delta_a);
    BodyView b = view_of(bodies.b, bodies.delta_b, bodies.motion_b);
    Manifold& manifold = contact.manifold;
    const Vec3 n = manifold.normal;
    const Vec3 dp = b.delta.position - a.delta.position;
    const Softness& softness = contact.softness;

    float total_normal_impulse = 0.0F;
    float total_twist_limit = 0.0F;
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
        point.peak_normal_impulse =
            std::max(point.peak_normal_impulse, new_impulse);
        total_normal_impulse += new_impulse;
        total_twist_limit += point.lever_arm * new_impulse;
        apply(a, b, r, n * delta_impulse);
    }

    if constexpr (!use_bias) {
        solve_friction(contact, a, b,
                       FrictionBudget{total_normal_impulse, total_twist_limit});
    }

    store(bodies.a, a);
    store(bodies.b, b);
}

} // namespace

void solve_contact(Contact& contact, const ContactBodies& bodies,
                   const SolverContext& context, bool use_bias) noexcept {
    if (use_bias) {
        solve_contact_pass<true>(contact, bodies, context);
    } else {
        solve_contact_pass<false>(contact, bodies, context);
    }
}

void apply_restitution(Contact& contact, const ContactBodies& bodies,
                       const SolverContext& context) noexcept {
    if (contact.restitution <= 0.0F) {
        return;
    }
    BodyView a = view_of(bodies.a, nullptr);
    BodyView b = view_of(bodies.b, nullptr, bodies.motion_b);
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
        point.peak_normal_impulse =
            std::max(point.peak_normal_impulse, new_impulse);
        apply(a, b, r, n * impulse);
    }
    store(bodies.a, a);
    store(bodies.b, b);
}

} // namespace voxel
