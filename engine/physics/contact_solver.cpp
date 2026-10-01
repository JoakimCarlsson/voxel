#include "physics/contact_solver.hpp"

#include "core/profiling.hpp"
#include "physics/body_access.hpp"

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdlib>
#include <numbers>
#include <type_traits>

namespace voxel {

namespace {

using simd::FloatW;
using solver::BodyState;
using solver::ContactConstraint;
using solver::null_index;
using solver::Q4;
using solver::Sym3;
using solver::V3;

constexpr float speculative_scale = 4.0F;
constexpr std::size_t parallel_threshold = 512;
constexpr std::uint32_t contacts_per_block = 16;
constexpr std::uint32_t bodies_per_block = 256;
constexpr float max_rotation_per_step = 0.25F * std::numbers::pi_v<float>;

/** Velocity, angular velocity and accumulated pose delta of one body, held
 * lane-wise. */
template <class F> struct BodyRefs {
    V3<F> velocity{};
    V3<F> angular_velocity{};
    V3<F> delta_position{};
    Q4<F> delta_rotation{};
};

/** The two bodies touched by a constraint. */
template <class F> struct BodyPair {
    BodyRefs<F> a{};
    BodyRefs<F> b{};
};

/** Contact anchors relative to the centres of body A and body B. */
template <class F> struct AnchorPair {
    V3<F> a{};
    V3<F> b{};
};

/** Accumulated normal impulse and twist limit that cap the friction of a
 * contact. */
template <class F> struct FrictionBudget {
    F normal_impulse{};
    F twist_limit{};
};

/** Body slot index per lane of a constraint bundle. */
template <class F>
using LaneIndices = std::array<std::uint32_t, simd::width_of<F>>;

/**
 * @brief Loads the solver state of the bodies named by each lane.
 * @param states Body state array indexed by slot.
 * @param index Body slot for every lane.
 * @return The bodies' velocities and pose deltas transposed to lane-wise form.
 */
template <class F>
[[nodiscard]] VOXEL_INLINE BodyRefs<F>
gather(const BodyState* states, const LaneIndices<F>& index) noexcept {
    if constexpr (std::is_same_v<F, float>) {
        const BodyState& s = states[index[0]];
        return {
            {s.velocity.x, s.velocity.y, s.velocity.z},
            {s.angular_velocity.x, s.angular_velocity.y, s.angular_velocity.z},
            {s.delta_position.x, s.delta_position.y, s.delta_position.z},
            {s.delta_rotation.x, s.delta_rotation.y, s.delta_rotation.z,
             s.delta_rotation.w}};
    } else if constexpr (simd::width_of<F> == 8) {
        const LaneIndices<FloatW> low{index[0], index[1], index[2], index[3]};
        const LaneIndices<FloatW> high{index[4], index[5], index[6], index[7]};
        const BodyRefs<FloatW> a = gather<FloatW>(states, low);
        const BodyRefs<FloatW> b = gather<FloatW>(states, high);
        const auto join = [](const V3<FloatW>& x, const V3<FloatW>& y) {
            return V3<F>{F(x.x, y.x), F(x.y, y.y), F(x.z, y.z)};
        };
        return {join(a.velocity, b.velocity),
                join(a.angular_velocity, b.angular_velocity),
                join(a.delta_position, b.delta_position),
                {F(a.delta_rotation.x, b.delta_rotation.x),
                 F(a.delta_rotation.y, b.delta_rotation.y),
                 F(a.delta_rotation.z, b.delta_rotation.z),
                 F(a.delta_rotation.w, b.delta_rotation.w)}};
    } else {
        std::array<std::array<FloatW, 4>, 4> groups{};
        for (std::size_t lane = 0; lane < 4; ++lane) {
            const float* base =
                reinterpret_cast<const float*>(&states[index[lane]]);
            for (std::size_t group = 0; group < 4; ++group) {
                groups[group][lane] = simd::load4(base + 4 * group);
            }
        }
        for (auto& group : groups) {
            simd::transpose4(group[0], group[1], group[2], group[3]);
        }
        return {{groups[0][0], groups[0][1], groups[0][2]},
                {groups[1][0], groups[1][1], groups[1][2]},
                {groups[2][0], groups[2][1], groups[2][2]},
                {groups[3][0], groups[3][1], groups[3][2], groups[3][3]}};
    }
}

/**
 * @brief Stores velocities back to the body states, skipping read-only bodies.
 * @param states Body state array indexed by slot.
 * @param writable Slots at or above this value are static or dummy and are
 * never written.
 * @param index Body slot for every lane.
 * @param body Lane-wise velocities to store.
 */
template <class F>
VOXEL_INLINE void scatter(BodyState* states, std::uint32_t writable,
                          const LaneIndices<F>& index,
                          const BodyRefs<F>& body) noexcept {
    const V3<F>& velocity = body.velocity;
    const V3<F>& angular_velocity = body.angular_velocity;
    if constexpr (std::is_same_v<F, float>) {
        if (index[0] < writable) {
            BodyState& s = states[index[0]];
            s.velocity = {velocity.x, velocity.y, velocity.z};
            s.angular_velocity = {angular_velocity.x, angular_velocity.y,
                                  angular_velocity.z};
        }
    } else {
        for (std::size_t lane = 0; lane < simd::width_of<F>; ++lane) {
            if (index[lane] >= writable) {
                continue;
            }
            float* base = reinterpret_cast<float*>(&states[index[lane]]);
            simd::store4(base, FloatW{simd::get_lane(velocity.x, lane),
                                      simd::get_lane(velocity.y, lane),
                                      simd::get_lane(velocity.z, lane), 0.0F});
            simd::store4(base + 4,
                         FloatW{simd::get_lane(angular_velocity.x, lane),
                                simd::get_lane(angular_velocity.y, lane),
                                simd::get_lane(angular_velocity.z, lane),
                                0.0F});
        }
    }
}

/**
 * @brief Gathers both bodies of a constraint.
 * @param states Body state array indexed by slot.
 * @param c Constraint naming the body slots.
 * @return The gathered pair.
 */
template <class F>
[[nodiscard]] VOXEL_INLINE BodyPair<F>
gather_pair(const BodyState* states, const ContactConstraint<F>& c) noexcept {
    return {gather<F>(states, c.body_a), gather<F>(states, c.body_b)};
}

/**
 * @brief Scatters both bodies of a constraint back to the body states.
 * @param states Body state array indexed by slot.
 * @param writable First slot that is not writable.
 * @param c Constraint naming the body slots.
 * @param bodies Lane-wise velocities to store.
 */
template <class F>
VOXEL_INLINE void scatter_pair(BodyState* states, std::uint32_t writable,
                               const ContactConstraint<F>& c,
                               const BodyPair<F>& bodies) noexcept {
    scatter<F>(states, writable, c.body_a, bodies.a);
    scatter<F>(states, writable, c.body_b, bodies.b);
}

/**
 * @brief Extracts the two anchors of a constraint point.
 * @param p Constraint point.
 * @return Anchors relative to body A and body B.
 */
template <class F>
[[nodiscard]] VOXEL_INLINE AnchorPair<F>
point_anchors(const solver::PointConstraint<F>& p) noexcept {
    return {p.anchor_a, p.anchor_b};
}

/**
 * @brief Applies an equal and opposite impulse at a contact anchor.
 * @param c Constraint holding the inverse masses and inertias.
 * @param bodies Bodies whose velocities are updated.
 * @param r Anchors relative to each body's centre.
 * @param impulse Impulse applied to body B and negated for body A.
 */
template <class F>
VOXEL_INLINE void apply_impulse(const ContactConstraint<F>& c,
                                BodyPair<F>& bodies, const AnchorPair<F>& r,
                                V3<F> impulse) noexcept {
    BodyRefs<F>& a = bodies.a;
    BodyRefs<F>& b = bodies.b;
    a.velocity = a.velocity - impulse * c.inverse_mass_a;
    a.angular_velocity =
        a.angular_velocity - multiply(c.inverse_inertia_a, cross(r.a, impulse));
    b.velocity = b.velocity + impulse * c.inverse_mass_b;
    b.angular_velocity =
        b.angular_velocity + multiply(c.inverse_inertia_b, cross(r.b, impulse));
}

/**
 * @brief Applies an equal and opposite angular impulse.
 * @param c Constraint holding the inverse inertias.
 * @param bodies Bodies whose angular velocities are updated.
 * @param impulse Angular impulse applied to body B and negated for body A.
 */
template <class F>
VOXEL_INLINE void apply_angular(const ContactConstraint<F>& c,
                                BodyPair<F>& bodies, V3<F> impulse) noexcept {
    bodies.a.angular_velocity =
        bodies.a.angular_velocity - multiply(c.inverse_inertia_a, impulse);
    bodies.b.angular_velocity =
        bodies.b.angular_velocity + multiply(c.inverse_inertia_b, impulse);
}

/**
 * @brief Measures the relative anchor velocity of B against A along a
 * direction.
 * @param bodies Bodies whose velocities are read.
 * @param r Anchors relative to each body's centre.
 * @param direction Direction to project onto.
 * @return Relative velocity component along direction.
 */
template <class F>
[[nodiscard]] VOXEL_INLINE F relative_velocity_along(const BodyPair<F>& bodies,
                                                     const AnchorPair<F>& r,
                                                     V3<F> direction) noexcept {
    const V3<F> va = bodies.a.velocity + cross(bodies.a.angular_velocity, r.a);
    const V3<F> vb = bodies.b.velocity + cross(bodies.b.angular_velocity, r.b);
    return dot(vb - va, direction);
}

/**
 * @brief Clamps a value into a range.
 * @param x Value to clamp.
 * @param low Lower bound.
 * @param high Upper bound.
 * @return x limited to [low, high].
 */
template <class F>
[[nodiscard]] VOXEL_INLINE F clamp_between(F x, F low, F high) noexcept {
    return simd::min(simd::max(x, low), high);
}

/**
 * @brief Applies the impulses accumulated in the previous step to the bodies.
 * @param c Constraint carrying the cached impulses.
 * @param states Body state array indexed by slot.
 * @param writable First slot that is not writable.
 */
template <class F>
VOXEL_INLINE void warm_start_constraint(ContactConstraint<F>& c,
                                        BodyState* states,
                                        std::uint32_t writable) noexcept {
    BodyPair<F> bodies = gather_pair(states, c);
    for (std::uint32_t i = 0; i < c.point_count; ++i) {
        const auto& p = c.points[i];
        apply_impulse(c, bodies, point_anchors(p), c.normal * p.normal_impulse);
    }
    const V3<F> tangential =
        c.tangent1 * c.tangent_impulse_x + c.tangent2 * c.tangent_impulse_y;
    const AnchorPair<F> friction_anchors{c.friction_anchor_a,
                                         c.friction_anchor_b};
    apply_impulse(c, bodies, friction_anchors, tangential);
    apply_angular(c, bodies, c.normal * c.twist_impulse + c.rolling_impulse);
    scatter_pair(states, writable, c, bodies);
}

/**
 * @brief Solves tangential, twist and rolling friction for one constraint.
 * @param c Constraint whose accumulated friction impulses are updated.
 * @param bodies Bodies whose velocities are updated.
 * @param budget Normal impulse and twist limit bounding the friction impulses.
 */
template <class F>
VOXEL_INLINE void solve_friction(ContactConstraint<F>& c, BodyPair<F>& bodies,
                                 const FrictionBudget<F>& budget) noexcept {
    const F zero(0.0F);
    const F one(1.0F);
    const F total_normal_impulse = budget.normal_impulse;
    const AnchorPair<F> anchors{c.friction_anchor_a, c.friction_anchor_b};
    const F max_friction = c.friction * total_normal_impulse;
    const F vt1 = relative_velocity_along(bodies, anchors, c.tangent1);
    const F vt2 = relative_velocity_along(bodies, anchors, c.tangent2);
    const F delta_x = -(c.tangent_mass_xx * vt1 + c.tangent_mass_xy * vt2);
    const F delta_y = -(c.tangent_mass_xy * vt1 + c.tangent_mass_yy * vt2);
    F total_x = c.tangent_impulse_x + delta_x;
    F total_y = c.tangent_impulse_y + delta_y;
    const F magnitude = simd::sqrt(total_x * total_x + total_y * total_y);
    const auto clamped = simd::both(simd::greater(magnitude, max_friction),
                                    simd::greater(magnitude, zero));
    const F scale = simd::select(clamped, max_friction / magnitude, one);
    total_x = total_x * scale;
    total_y = total_y * scale;
    const V3<F> impulse = c.tangent1 * (total_x - c.tangent_impulse_x) +
                          c.tangent2 * (total_y - c.tangent_impulse_y);
    c.tangent_impulse_x = total_x;
    c.tangent_impulse_y = total_y;
    apply_impulse(c, bodies, anchors, impulse);

    const F max_twist = c.friction * budget.twist_limit;
    const F twist_velocity =
        dot(bodies.b.angular_velocity - bodies.a.angular_velocity, c.normal);
    F twist = c.twist_impulse - c.twist_mass * twist_velocity;
    twist = clamp_between(twist, -max_twist, max_twist);
    const F twist_delta = twist - c.twist_impulse;
    c.twist_impulse = twist;
    apply_angular(c, bodies, c.normal * twist_delta);

    const F max_rolling = c.rolling_resistance * total_normal_impulse;
    const V3<F> relative =
        bodies.b.angular_velocity - bodies.a.angular_velocity;
    V3<F> rolling = c.rolling_impulse - multiply(c.rolling_mass, relative);
    const F rolling_magnitude = simd::sqrt(dot(rolling, rolling));
    const auto rolling_clamped =
        simd::both(simd::greater(rolling_magnitude, max_rolling),
                   simd::greater(rolling_magnitude, zero));
    const F rolling_scale =
        simd::select(rolling_clamped, max_rolling / rolling_magnitude, one);
    rolling = rolling * rolling_scale;
    const V3<F> rolling_delta = rolling - c.rolling_impulse;
    c.rolling_impulse = rolling;
    apply_angular(c, bodies, rolling_delta);
}

/**
 * @brief Solves the normal constraint of every point, and friction when
 * relaxing.
 * @tparam use_bias True for the soft biased pass, false for the relax pass that
 * also solves friction.
 * @param c Constraint to solve.
 * @param states Body state array indexed by slot.
 * @param writable First slot that is not writable.
 * @param context Step parameters.
 */
template <class F, bool use_bias>
VOXEL_INLINE void solve_constraint(ContactConstraint<F>& c, BodyState* states,
                                   std::uint32_t writable,
                                   const SolverContext& context) noexcept {
    BodyPair<F> bodies = gather_pair(states, c);
    const BodyRefs<F>& a = bodies.a;
    const BodyRefs<F>& b = bodies.b;
    const F zero(0.0F);
    const F one(1.0F);
    const F inv_h(context.inv_h);
    const F push_out(-context.push_out_speed);
    const V3<F> dp = b.delta_position - a.delta_position;

    F total_normal_impulse(0.0F);
    F total_twist_limit(0.0F);
    for (std::uint32_t i = 0; i < c.point_count; ++i) {
        auto& p = c.points[i];
        const V3<F> ds = dp + rotate(b.delta_rotation, p.anchor_b) -
                         rotate(a.delta_rotation, p.anchor_a);
        const F s = dot(ds, c.normal) + p.base_separation;
        const auto separated = simd::greater(s, zero);
        F bias = s * inv_h;
        F mass_scale = one;
        F impulse_scale = zero;
        if constexpr (use_bias) {
            const F soft_bias =
                simd::max(c.mass_scale * c.bias_rate * s, push_out);
            bias = simd::select(separated, bias, soft_bias);
            mass_scale = simd::select(separated, one, c.mass_scale);
            impulse_scale = simd::select(separated, zero, c.impulse_scale);
        } else {
            bias = simd::select(separated, bias, zero);
        }
        const F vn =
            relative_velocity_along(bodies, point_anchors(p), c.normal);
        F delta_impulse = -p.normal_mass * (mass_scale * vn + bias) -
                          impulse_scale * p.normal_impulse;
        const F new_impulse = simd::max(p.normal_impulse + delta_impulse, zero);
        delta_impulse = new_impulse - p.normal_impulse;
        p.normal_impulse = new_impulse;
        p.total_normal_impulse = p.total_normal_impulse + new_impulse;
        p.peak_normal_impulse = simd::max(p.peak_normal_impulse, new_impulse);
        total_normal_impulse = total_normal_impulse + new_impulse;
        total_twist_limit = total_twist_limit + p.lever_arm * new_impulse;
        apply_impulse(c, bodies, point_anchors(p), c.normal * delta_impulse);
    }

    if constexpr (!use_bias) {
        solve_friction(
            c, bodies,
            FrictionBudget<F>{total_normal_impulse, total_twist_limit});
    }

    scatter_pair(states, writable, c, bodies);
}

/**
 * @brief Applies restitution to points that approached faster than the
 * threshold.
 * @param c Constraint to solve; lanes without restitution are untouched.
 * @param states Body state array indexed by slot.
 * @param writable First slot that is not writable.
 * @param context Step parameters.
 */
template <class F>
VOXEL_INLINE void
restitution_constraint(ContactConstraint<F>& c, BodyState* states,
                       std::uint32_t writable,
                       const SolverContext& context) noexcept {
    const F zero(0.0F);
    const F threshold(-context.restitution_threshold);
    const auto bouncy = simd::greater(c.restitution, zero);
    if (!simd::any(bouncy)) {
        return;
    }
    BodyPair<F> bodies = gather_pair(states, c);
    for (std::uint32_t i = 0; i < c.point_count; ++i) {
        auto& p = c.points[i];
        const auto active =
            simd::both(simd::both(bouncy, simd::less_equal(p.relative_velocity,
                                                           threshold)),
                       simd::not_equal(p.total_normal_impulse, zero));
        const F vn =
            relative_velocity_along(bodies, point_anchors(p), c.normal);
        F impulse = -p.normal_mass * (vn + c.restitution * p.relative_velocity);
        const F new_impulse = simd::max(p.normal_impulse + impulse, zero);
        impulse = simd::select(active, new_impulse - p.normal_impulse, zero);
        p.normal_impulse = simd::select(active, new_impulse, p.normal_impulse);
        p.total_normal_impulse =
            p.total_normal_impulse + simd::select(active, new_impulse, zero);
        p.peak_normal_impulse =
            simd::select(active, simd::max(p.peak_normal_impulse, new_impulse),
                         p.peak_normal_impulse);
        apply_impulse(c, bodies, point_anchors(p), c.normal * impulse);
    }
    scatter_pair(states, writable, c, bodies);
}

/**
 * @brief Writes the solved impulses of every occupied lane back to its contact.
 * @param c Solved constraint or bundle.
 * @param contacts Contacts indexed by the lanes' contact index; null lanes are
 * skipped.
 */
template <class F>
void store_lanes(const ContactConstraint<F>& c, std::span<Contact> contacts) {
    for (std::size_t lane = 0; lane < simd::width_of<F>; ++lane) {
        if (c.contact[lane] == null_index) {
            continue;
        }
        Contact& contact = contacts[c.contact[lane]];
        Manifold& manifold = contact.manifold;
        for (std::uint32_t i = 0; i < manifold.point_count; ++i) {
            ManifoldPoint& point = manifold.points[i];
            point.normal_impulse =
                simd::get_lane(c.points[i].normal_impulse, lane);
            point.total_normal_impulse =
                simd::get_lane(c.points[i].total_normal_impulse, lane);
            point.peak_normal_impulse =
                simd::get_lane(c.points[i].peak_normal_impulse, lane);
        }
        FrictionImpulses& friction = contact.friction_impulses;
        friction.tangent = {simd::get_lane(c.tangent_impulse_x, lane),
                            simd::get_lane(c.tangent_impulse_y, lane)};
        friction.twist = simd::get_lane(c.twist_impulse, lane);
        friction.rolling = {simd::get_lane(c.rolling_impulse.x, lane),
                            simd::get_lane(c.rolling_impulse.y, lane),
                            simd::get_lane(c.rolling_impulse.z, lane)};
    }
}

/**
 * @brief Builds a unit vector perpendicular to a unit vector.
 * @param n Unit vector.
 * @return A unit vector perpendicular to n.
 */
[[nodiscard]] Vec3 perpendicular(Vec3 n) noexcept {
    if (std::fabs(n.x) > 0.57735F) {
        return normalize(Vec3{n.y, -n.x, 0.0F});
    }
    return normalize(Vec3{0.0F, n.z, -n.y});
}

/**
 * @brief Converts a Vec3 to the scalar solver vector.
 * @param v Vector to convert.
 * @return The same components as a V3<float>.
 */
[[nodiscard]] V3<float> pack(Vec3 v) noexcept {
    return {v.x, v.y, v.z};
}

/** Scalar view of one body used while preparing constraints. */
struct PrepBody {
    Vec3 velocity{};
    Vec3 angular_velocity{};
    float inverse_mass{};
    Basis inverse_inertia{Basis{} * 0.0F};
    Vec3 center{};
};

/**
 * @brief Computes the effective mass along a direction at two anchors.
 * @param a First body.
 * @param b Second body.
 * @param ra Anchor relative to a's centre.
 * @param rb Anchor relative to b's centre.
 * @param direction Constraint direction.
 * @return Inverse of the combined inverse mass, or zero when both bodies are
 * immovable.
 */
[[nodiscard]] float effective_mass(const PrepBody& a, const PrepBody& b,
                                   Vec3 ra, Vec3 rb, Vec3 direction) noexcept {
    const Vec3 rna = cross(ra, direction);
    const Vec3 rnb = cross(rb, direction);
    const float k = a.inverse_mass + b.inverse_mass +
                    dot(rna, a.inverse_inertia * rna) +
                    dot(rnb, b.inverse_inertia * rnb);
    return k > 0.0F ? 1.0F / k : 0.0F;
}

/** Contact anchors relative to the centres of body A and body B. */
struct PrepAnchors {
    Vec3 a{};
    Vec3 b{};
};

/**
 * @brief Computes the relative anchor velocity of B against A along a
 * direction.
 * @param a First body.
 * @param b Second body.
 * @param r Anchors relative to each body's centre.
 * @param direction Direction to project onto.
 * @return Relative velocity component along direction.
 */
[[nodiscard]] float prep_relative_velocity(const PrepBody& a, const PrepBody& b,
                                           const PrepAnchors& r,
                                           Vec3 direction) noexcept {
    const Vec3 va = a.velocity + cross(a.angular_velocity, r.a);
    const Vec3 vb = b.velocity + cross(b.angular_velocity, r.b);
    return dot(vb - va, direction);
}

/** Tangent basis and tuning needed to prepare the friction of a contact. */
struct FrictionSetup {
    Vec3 tangent1{};
    Vec3 tangent2{};
    float rolling_resistance{};
    float speculative{};
};

/**
 * @brief Computes friction anchors, lever arms and tangent, twist and rolling
 * masses.
 * @param c Constraint whose points already hold their anchors; friction fields
 * are filled in.
 * @param manifold Contact manifold the constraint was built from.
 * @param a First body.
 * @param b Second body.
 * @param setup Tangent basis, rolling resistance and speculative distance.
 */
void prepare_friction(ContactConstraint<float>& c, const Manifold& manifold,
                      const PrepBody& a, const PrepBody& b,
                      const FrictionSetup& setup) noexcept {
    const Vec3 tangent1 = setup.tangent1;
    const Vec3 tangent2 = setup.tangent2;
    const float rolling_resistance = setup.rolling_resistance;
    const float speculative = setup.speculative;
    Vec3 center_a{};
    Vec3 center_b{};
    float total_weight = 0.0F;
    const float inv_tau = 1.0F / speculative;
    for (std::uint32_t i = 0; i < manifold.point_count; ++i) {
        const ManifoldPoint& point = manifold.points[i];
        const float weight = std::clamp(2.0F - point.separation * inv_tau,
                                        min_friction_weight, 1.0F);
        const auto& pc = c.points[i];
        center_a = center_a +
                   Vec3{pc.anchor_a.x, pc.anchor_a.y, pc.anchor_a.z} * weight;
        center_b = center_b +
                   Vec3{pc.anchor_b.x, pc.anchor_b.y, pc.anchor_b.z} * weight;
        total_weight += weight;
    }
    const float inv_weight = total_weight > 0.0F ? 1.0F / total_weight : 0.0F;
    const Vec3 anchor_a = center_a * inv_weight;
    const Vec3 anchor_b = center_b * inv_weight;
    c.friction_anchor_a = pack(anchor_a);
    c.friction_anchor_b = pack(anchor_b);

    for (std::uint32_t i = 0; i < manifold.point_count; ++i) {
        auto& pc = c.points[i];
        const Vec3 point_anchor{pc.anchor_a.x, pc.anchor_a.y, pc.anchor_a.z};
        pc.lever_arm = length(point_anchor - anchor_a);
    }

    const Vec3 rta1 = cross(anchor_a, tangent1);
    const Vec3 rta2 = cross(anchor_a, tangent2);
    const Vec3 rtb1 = cross(anchor_b, tangent1);
    const Vec3 rtb2 = cross(anchor_b, tangent2);
    const float inv_mass = a.inverse_mass + b.inverse_mass;
    const float kxx = inv_mass + dot(rta1, a.inverse_inertia * rta1) +
                      dot(rtb1, b.inverse_inertia * rtb1);
    const float kyy = inv_mass + dot(rta2, a.inverse_inertia * rta2) +
                      dot(rtb2, b.inverse_inertia * rtb2);
    const float kxy = dot(rta1, a.inverse_inertia * rta2) +
                      dot(rtb1, b.inverse_inertia * rtb2);
    const float tangent_det = kxx * kyy - kxy * kxy;
    if (tangent_det != 0.0F) {
        const float inv = 1.0F / tangent_det;
        c.tangent_mass_xx = kyy * inv;
        c.tangent_mass_xy = -kxy * inv;
        c.tangent_mass_yy = kxx * inv;
    }

    const Vec3 normal = manifold.normal;
    const Basis angular = a.inverse_inertia + b.inverse_inertia;
    const float twist = dot(normal, angular * normal);
    c.twist_mass = twist > 0.0F ? 1.0F / twist : 0.0F;
    if (rolling_resistance > 0.0F && determinant(angular) > 0.0F) {
        c.rolling_mass = solver::sym_from_basis(inverse(angular));
    }
}

} // namespace

void ContactSolver::build_bodies(const SolverInputs& inputs) {
    const SolverContext& context = inputs.context;
    const auto count = static_cast<std::uint32_t>(inputs.active_bodies.size());
    writable_count_ = count;
    dummy_index_ = count;
    states_.assign(static_cast<std::size_t>(count) + 1U, BodyState{});
    props_.assign(static_cast<std::size_t>(count) + 1U, BodyProps{});
    static_lookup_.assign(inputs.static_motions.size(), null_index);
    for (std::uint32_t i = 0; i < count; ++i) {
        const ActiveBody& active = inputs.active_bodies[i];
        const RigidBody& body = *active.body;
        BodyState& state = states_[i];
        BodyProps& props = props_[i];
        state.velocity = body.linear_velocity();
        state.angular_velocity = body.angular_velocity();
        props.center = body.world_center_of_mass();
        props.inverse_mass = body.inverse_mass();
        props.inverse_inertia = body.inverse_inertia_world();
        props.rotation = body.rotation();
        props.force = PhysicsWorldAccess::applied_force(body) +
                      body.constant_force() +
                      context.gravity * (body.gravity_scale() * body.mass());
        props.torque =
            PhysicsWorldAccess::applied_torque(body) + body.constant_torque();
        props.linear_damping = 1.0F / (1.0F + context.h * body.linear_damp());
        props.angular_damping = 1.0F / (1.0F + context.h * body.angular_damp());
    }
}

std::uint32_t ContactSolver::read_only_static(const SolverInputs& inputs,
                                              std::uint32_t fixed_index) {
    if (fixed_index >= inputs.static_motions.size()) {
        return dummy_index_;
    }
    std::uint32_t& entry = static_lookup_[fixed_index];
    if (entry == null_index) {
        const KinematicMotion& motion = inputs.static_motions[fixed_index];
        BodyState state{};
        state.velocity = motion.velocity;
        state.angular_velocity = motion.angular_velocity;
        BodyProps props{};
        props.center = motion.center;
        entry = static_cast<std::uint32_t>(states_.size());
        states_.push_back(state);
        props_.push_back(props);
    }
    return entry;
}

void ContactSolver::collect_entries(const SolverInputs& inputs) {
    entries_.clear();
    colors_.clear();
    for (std::uint32_t color = 0; color < graph_color_count; ++color) {
        for (const std::uint32_t index : inputs.colors[color]) {
            const Contact& contact = inputs.contacts[index];
            const std::uint32_t body_a =
                inputs.body_local[contact.shape_a.rigid.index];
            const bool b_fixed = contact.shape_b.is_static();
            const std::uint32_t body_b =
                b_fixed ? read_only_static(inputs, contact.shape_b.fixed.index)
                        : inputs.body_local[contact.shape_b.rigid.index];
            entries_.push_back({index, body_a, body_b, b_fixed});
            colors_.push_back(static_cast<std::uint8_t>(color));
        }
    }
}

void ContactSolver::prepare_entry(const SolverInputs& inputs,
                                  const Entry& entry,
                                  ScalarConstraint& out) const {
    const SolverContext& context = inputs.context;
    Contact& contact = inputs.contacts[entry.contact];
    const auto prep = [&](std::uint32_t body) {
        PrepBody view{};
        const BodyProps& props = props_[body];
        view.velocity = states_[body].velocity;
        view.angular_velocity = states_[body].angular_velocity;
        view.inverse_mass = props.inverse_mass;
        view.inverse_inertia = props.inverse_inertia;
        view.center = props.center;
        return view;
    };
    const PrepBody a = prep(entry.body_a);
    const PrepBody b = prep(entry.body_b);

    ScalarConstraint c{};
    c.body_a = {entry.body_a};
    c.body_b = {entry.body_b};
    c.contact = {entry.contact};
    Manifold& manifold = contact.manifold;
    c.point_count = manifold.point_count;
    const Vec3 n = manifold.normal;
    const Vec3 tangent1 = perpendicular(n);
    const Vec3 tangent2 = cross(tangent1, n);
    c.normal = pack(n);
    c.tangent1 = pack(tangent1);
    c.tangent2 = pack(tangent2);
    const Softness& softness =
        entry.b_fixed ? context.static_softness : context.contact_softness;
    c.bias_rate = softness.bias_rate;
    c.mass_scale = softness.mass_scale;
    c.impulse_scale = softness.impulse_scale;
    c.friction = contact.friction;
    c.restitution = contact.restitution;
    c.rolling_resistance = contact.rolling_resistance;
    c.inverse_mass_a = a.inverse_mass;
    c.inverse_mass_b = b.inverse_mass;
    c.inverse_inertia_a = solver::sym_from_basis(a.inverse_inertia);
    c.inverse_inertia_b = solver::sym_from_basis(b.inverse_inertia);

    for (std::uint32_t i = 0; i < manifold.point_count; ++i) {
        ManifoldPoint& point = manifold.points[i];
        auto& pc = c.points[i];
        const Vec3 anchor_a = point.point - a.center;
        const Vec3 anchor_b = point.point - b.center;
        pc.anchor_a = pack(anchor_a);
        pc.anchor_b = pack(anchor_b);
        pc.base_separation = point.separation - dot(anchor_b - anchor_a, n);
        pc.normal_mass = effective_mass(a, b, anchor_a, anchor_b, n);
        pc.relative_velocity =
            prep_relative_velocity(a, b, PrepAnchors{anchor_a, anchor_b}, n);
        pc.normal_impulse = point.normal_impulse;
        point.relative_velocity = pc.relative_velocity;
    }
    prepare_friction(c, manifold, a, b,
                     FrictionSetup{tangent1, tangent2,
                                   contact.rolling_resistance,
                                   speculative_scale * context.linear_slop});
    const FrictionImpulses& impulses = contact.friction_impulses;
    c.tangent_impulse_x = impulses.tangent.x;
    c.tangent_impulse_y = impulses.tangent.y;
    c.twist_impulse = impulses.twist;
    c.rolling_impulse = pack(impulses.rolling);
    out = c;
}

void ContactSolver::prepare_constraints(const SolverInputs& inputs) {
    collect_entries(inputs);
    scalars_.resize(entries_.size());
    const auto prepare_range = [&](std::size_t begin, std::size_t end) {
        for (std::size_t i = begin; i < end; ++i) {
            prepare_entry(inputs, entries_[i], scalars_[i]);
        }
    };
    if (inputs.pool != nullptr && entries_.size() >= parallel_threshold) {
        inputs.pool->parallel_for(entries_.size(), 128, prepare_range);
    } else {
        prepare_range(0, entries_.size());
    }
    bundle_colors(inputs);
}

void ContactSolver::bundle_colors(const SolverInputs& inputs) {
    std::array<std::uint32_t, graph_color_count + 1> counts{};
    for (const std::uint8_t color : colors_) {
        ++counts[color + 1U];
    }
    for (std::uint32_t color = 0; color < graph_color_count; ++color) {
        counts[color + 1U] += counts[color];
    }
    color_start_ = counts;
    order_.resize(entries_.size());
    for (std::uint32_t i = 0; i < entries_.size(); ++i) {
        order_[counts[colors_[i]]++] = i;
    }

    overflow_.assign(order_.begin() + color_start_[overflow_color],
                     order_.end());

    const std::uint32_t lanes = lanes_;
    std::uint32_t bundles = 0;
    for (std::uint32_t color = 0; color < overflow_color; ++color) {
        const std::uint32_t members =
            color_start_[color + 1U] - color_start_[color];
        color_begin_[color] = bundles;
        bundles += (members + lanes - 1U) / lanes;
        color_end_[color] = bundles;
    }

    const auto pack_bundles =
        [&]<class W>(std::vector<solver::ContactConstraint<W>>& storage) {
            constexpr std::uint32_t width = simd::width_of<W>;
            storage.resize(bundles);
            const auto pack_range = [&](std::size_t begin, std::size_t end) {
                for (std::size_t bundle_index = begin; bundle_index < end;
                     ++bundle_index) {
                    std::uint32_t color = 0;
                    while (color_end_[color] <= bundle_index) {
                        ++color;
                    }
                    const std::uint32_t first =
                        color_start_[color] +
                        (static_cast<std::uint32_t>(bundle_index) -
                         color_begin_[color]) *
                            width;
                    const std::uint32_t last =
                        std::min(first + width, color_start_[color + 1U]);
                    solver::ContactConstraint<W> bundle{};
                    bundle.body_a.fill(dummy_index_);
                    bundle.body_b.fill(dummy_index_);
                    bundle.contact.fill(null_index);
                    for (std::uint32_t member = first; member < last;
                         ++member) {
                        const std::uint32_t lane = member - first;
                        ScalarConstraint source = scalars_[order_[member]];
                        bundle.body_a[lane] = source.body_a[0];
                        bundle.body_b[lane] = source.body_b[0];
                        bundle.contact[lane] = source.contact[0];
                        bundle.point_count =
                            std::max(bundle.point_count, source.point_count);
                        solver::zip_constraint_values(
                            bundle, source, [lane](W& target, float value) {
                                simd::set_lane(target, lane, value);
                            });
                    }
                    storage[bundle_index] = bundle;
                }
            };
            if (inputs.pool != nullptr &&
                bundles >= parallel_threshold / width) {
                inputs.pool->parallel_for(bundles, 32, pack_range);
            } else {
                pack_range(0, bundles);
            }
        };
#if defined(VOXEL_SIMD_WIDE8)
    if (lanes == 8) {
        pack_bundles(wide8_);
        return;
    }
#endif
    pack_bundles(wide4_);
}

void ContactSolver::add_stage(StageKind kind, std::uint32_t color,
                              std::uint32_t begin, std::uint32_t end,
                              std::uint32_t grain) {
    if (begin == end) {
        return;
    }
    Stage stage{};
    stage.kind = kind;
    stage.color = color;
    stage.begin = begin;
    stage.end = end;
    stage.grain = grain;
    stage.blocks = (end - begin + grain - 1U) / grain;
    stages_.push_back(stage);
}

void ContactSolver::add_constraint_stages(StageKind kind) {
    const auto overflow_size = static_cast<std::uint32_t>(overflow_.size());
    add_stage(kind, overflow_color, 0, overflow_size,
              std::max(overflow_size, 1U));
    for (std::uint32_t color = 0; color < overflow_color; ++color) {
        add_stage(kind, color, color_begin_[color], color_end_[color],
                  std::max(1U, contacts_per_block / lanes_));
    }
}

void ContactSolver::plan_stages(const SolverContext& context) {
    stages_.clear();
    for (std::uint32_t substep = 0; substep < context.substeps; ++substep) {
        add_stage(StageKind::IntegrateVelocities, 0, 0, writable_count_,
                  bodies_per_block);
        add_constraint_stages(StageKind::WarmStart);
        add_constraint_stages(StageKind::SolveBiased);
        add_stage(StageKind::IntegratePositions, 0, 0, writable_count_,
                  bodies_per_block);
        add_constraint_stages(StageKind::SolveRelax);
    }
    add_constraint_stages(StageKind::Restitution);
    if (progress_capacity_ < stages_.size()) {
        progress_capacity_ = stages_.size() * 2;
        progress_ = std::make_unique<StageProgress[]>(progress_capacity_);
    }
    for (std::size_t i = 0; i < stages_.size(); ++i) {
        progress_[i].next.store(0, std::memory_order_relaxed);
        progress_[i].done.store(0, std::memory_order_relaxed);
    }
}

void ContactSolver::run_block(const Stage& stage, std::uint32_t block,
                              const SolverContext& context) {
    BodyState* states = states_.data();
    const std::uint32_t begin = stage.begin + block * stage.grain;
    const std::uint32_t end = std::min(stage.end, begin + stage.grain);
    switch (stage.kind) {
    case StageKind::IntegrateVelocities:
        for (std::uint32_t i = begin; i < end; ++i) {
            BodyState& state = states_[i];
            const BodyProps& props = props_[i];
            const float h = context.h;
            state.velocity =
                (state.velocity + props.force * (props.inverse_mass * h)) *
                props.linear_damping;
            state.angular_velocity =
                (state.angular_velocity +
                 props.inverse_inertia * props.torque * h) *
                props.angular_damping;
        }
        return;
    case StageKind::IntegratePositions: {
        const float h = context.h;
        const float max_angular_speed = max_rotation_per_step * context.inv_dt;
        for (std::uint32_t i = begin; i < end; ++i) {
            BodyState& state = states_[i];
            BodyProps& props = props_[i];
            const float angular_speed = length(state.angular_velocity);
            if (angular_speed > max_angular_speed) {
                state.angular_velocity = state.angular_velocity *
                                         (max_angular_speed / angular_speed);
            }
            const Vec3 step = state.velocity * h;
            const Vec3 turn = state.angular_velocity * h;
            props.center = props.center + step;
            props.rotation = integrate_rotation(props.rotation, turn);
            state.delta_position = state.delta_position + step;
            state.delta_rotation =
                integrate_rotation(state.delta_rotation, turn);
        }
        return;
    }
    default:
        break;
    }

    const auto run = [&]<class F, class Constraint>(Constraint& c) {
        switch (stage.kind) {
        case StageKind::WarmStart:
            warm_start_constraint<F>(c, states, writable_count_);
            break;
        case StageKind::SolveBiased:
            solve_constraint<F, true>(c, states, writable_count_, context);
            break;
        case StageKind::SolveRelax:
            solve_constraint<F, false>(c, states, writable_count_, context);
            break;
        case StageKind::Restitution:
            restitution_constraint<F>(c, states, writable_count_, context);
            break;
        default:
            break;
        }
    };
    if (stage.color == overflow_color) {
        for (std::uint32_t i = begin; i < end; ++i) {
            run.template operator()<float>(scalars_[overflow_[i]]);
        }
    } else {
#if defined(VOXEL_SIMD_WIDE8)
        if (lanes_ == 8) {
            run_wide8(stage.kind, wide8_.data(), begin, end, states,
                      writable_count_, context);
            return;
        }
#endif
        for (std::uint32_t i = begin; i < end; ++i) {
            run.template operator()<FloatW>(wide4_[i]);
        }
    }
}

#if defined(VOXEL_SIMD_WIDE8)

__attribute__((target("avx2"))) void
ContactSolver::run_wide8(StageKind kind, Wide8Constraint* bundles,
                         std::uint32_t begin, std::uint32_t end,
                         BodyState* states, std::uint32_t writable,
                         const SolverContext& context) {
    switch (kind) {
    case StageKind::WarmStart:
        for (std::uint32_t i = begin; i < end; ++i) {
            warm_start_constraint<simd::FloatW8>(bundles[i], states, writable);
        }
        break;
    case StageKind::SolveBiased:
        for (std::uint32_t i = begin; i < end; ++i) {
            solve_constraint<simd::FloatW8, true>(bundles[i], states, writable,
                                                  context);
        }
        break;
    case StageKind::SolveRelax:
        for (std::uint32_t i = begin; i < end; ++i) {
            solve_constraint<simd::FloatW8, false>(bundles[i], states, writable,
                                                   context);
        }
        break;
    case StageKind::Restitution:
        for (std::uint32_t i = begin; i < end; ++i) {
            restitution_constraint<simd::FloatW8>(bundles[i], states, writable,
                                                  context);
        }
        break;
    default:
        break;
    }
}

#endif

void ContactSolver::select_lanes() noexcept {
    bool wide8 = false;
#if defined(VOXEL_SIMD_WIDE8)
    wide8 = __builtin_cpu_supports("avx2") != 0;
#endif
    const std::uint32_t wanted = lane_preference_ == 0 ? 8U : lane_preference_;
    lanes_ = wanted >= 8U && wide8 ? 8U : 4U;
}

void ContactSolver::run_stages(const SolverContext& context, TaskPool* pool) {
    const auto stage_count = static_cast<std::uint32_t>(stages_.size());
    const bool parallel = pool != nullptr && pool->thread_count() > 1 &&
                          entries_.size() >= parallel_threshold;
    if (!parallel) {
        for (const Stage& stage : stages_) {
            for (std::uint32_t block = 0; block < stage.blocks; ++block) {
                run_block(stage, block, context);
            }
        }
        return;
    }

    std::atomic<std::uint32_t> current{0};
    const auto work = [&](std::uint32_t index) {
        const Stage& stage = stages_[index];
        StageProgress& progress = progress_[index];
        for (;;) {
            const std::uint32_t block =
                progress.next.fetch_add(1, std::memory_order_relaxed);
            if (block >= stage.blocks) {
                return;
            }
            run_block(stage, block, context);
            progress.done.fetch_add(1, std::memory_order_release);
        }
    };
    pool->run([&](std::uint32_t worker) {
        if (worker == 0) {
            for (std::uint32_t index = 0; index < stage_count; ++index) {
                if (index != 0) {
                    current.store(index, std::memory_order_release);
                }
                work(index);
                while (progress_[index].done.load(std::memory_order_acquire) !=
                       stages_[index].blocks) {
                    TaskPool::relax();
                }
            }
            current.store(stage_count, std::memory_order_release);
            return;
        }
        std::uint32_t seen = null_index;
        for (;;) {
            const std::uint32_t index = current.load(std::memory_order_acquire);
            if (index >= stage_count) {
                return;
            }
            if (index == seen) {
                TaskPool::relax();
                continue;
            }
            seen = index;
            work(index);
        }
    });
}

void ContactSolver::store_results(const SolverInputs& inputs) {
    const auto spread = [&](std::size_t count, std::size_t grain, auto&& body) {
        if (inputs.pool != nullptr && entries_.size() >= parallel_threshold) {
            inputs.pool->parallel_for(count, grain, body);
        } else {
            body(std::size_t{0}, count);
        }
    };
    for (const std::uint32_t index : overflow_) {
        store_lanes<float>(scalars_[index], inputs.contacts);
    }
    const auto store_bundles =
        [&]<class W>(const std::vector<solver::ContactConstraint<W>>& storage) {
            spread(storage.size(), 64, [&](std::size_t begin, std::size_t end) {
                for (std::size_t i = begin; i < end; ++i) {
                    store_lanes<W>(storage[i], inputs.contacts);
                }
            });
        };
#if defined(VOXEL_SIMD_WIDE8)
    if (lanes_ == 8) {
        store_bundles(wide8_);
    } else {
        store_bundles(wide4_);
    }
#else
    store_bundles(wide4_);
#endif
    spread(writable_count_, 128, [&](std::size_t begin, std::size_t end) {
        for (std::size_t i = begin; i < end; ++i) {
            const ActiveBody& active = inputs.active_bodies[i];
            const BodyState& state = states_[i];
            const BodyProps& props = props_[i];
            RigidBody& body = *active.body;
            PhysicsWorldAccess::linear_velocity(body) = state.velocity;
            PhysicsWorldAccess::angular_velocity(body) = state.angular_velocity;
            PhysicsWorldAccess::set_pose(body, props.center, props.rotation);
            inputs.deltas[i] =
                BodyDelta{state.delta_position, state.delta_rotation};
        }
    });
}

void ContactSolver::solve(const SolverInputs& inputs) {
    using Clock = std::chrono::steady_clock;
    const auto elapsed = [](Clock::time_point from) {
        return std::chrono::duration<double, std::milli>(Clock::now() - from)
            .count();
    };
    const SolverContext& context = inputs.context;
    select_lanes();
    auto mark = Clock::now();
    {
        VOXEL_PROFILE_ZONE("prepare contacts");
        build_bodies(inputs);
        prepare_constraints(inputs);
        plan_stages(context);
    }
    timings_.prepare_ms = elapsed(mark);
    mark = Clock::now();
    {
        VOXEL_PROFILE_ZONE("solve contacts");
        run_stages(context, inputs.pool);
    }
    timings_.iterate_ms = elapsed(mark);
    mark = Clock::now();
    store_results(inputs);
    timings_.store_ms = elapsed(mark);
}

} // namespace voxel
