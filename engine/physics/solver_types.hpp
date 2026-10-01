#pragma once

#include "physics/simd.hpp"

#include <array>
#include <cstddef>
#include <cstdint>
#include <voxel/math.hpp>

namespace voxel::solver {

inline constexpr std::uint32_t max_points = 4;
inline constexpr std::uint32_t null_index = 0xFFFFFFFFU;

/** Three-component vector whose components are scalars or SIMD lanes. */
template <class F> struct V3 {
    F x{};
    F y{};
    F z{};
};

/** Quaternion whose components are scalars or SIMD lanes. */
template <class F> struct Q4 {
    F x{};
    F y{};
    F z{};
    F w{};
};

/** Symmetric 3x3 matrix stored as its six unique components. */
template <class F> struct Sym3 {
    F xx{};
    F xy{};
    F xz{};
    F yy{};
    F yz{};
    F zz{};
};

/**
 * @brief Adds two vectors.
 * @param a Left operand.
 * @param b Right operand.
 * @return Component-wise sum.
 */
template <class F>
[[nodiscard]] VOXEL_INLINE V3<F> operator+(V3<F> a, V3<F> b) noexcept {
    return {a.x + b.x, a.y + b.y, a.z + b.z};
}

/**
 * @brief Subtracts two vectors.
 * @param a Left operand.
 * @param b Right operand.
 * @return Component-wise difference.
 */
template <class F>
[[nodiscard]] VOXEL_INLINE V3<F> operator-(V3<F> a, V3<F> b) noexcept {
    return {a.x - b.x, a.y - b.y, a.z - b.z};
}

/**
 * @brief Scales a vector.
 * @param a Vector.
 * @param s Scale factor.
 * @return Scaled vector.
 */
template <class F>
[[nodiscard]] VOXEL_INLINE V3<F> operator*(V3<F> a, F s) noexcept {
    return {a.x * s, a.y * s, a.z * s};
}

/**
 * @brief Computes the dot product.
 * @param a Left operand.
 * @param b Right operand.
 * @return Dot product.
 */
template <class F> [[nodiscard]] VOXEL_INLINE F dot(V3<F> a, V3<F> b) noexcept {
    return a.x * b.x + a.y * b.y + a.z * b.z;
}

/**
 * @brief Computes the cross product.
 * @param a Left operand.
 * @param b Right operand.
 * @return Cross product a x b.
 */
template <class F>
[[nodiscard]] VOXEL_INLINE V3<F> cross(V3<F> a, V3<F> b) noexcept {
    return {a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z,
            a.x * b.y - a.y * b.x};
}

/**
 * @brief Multiplies a symmetric matrix by a vector.
 * @param m Matrix.
 * @param v Vector.
 * @return The product m v.
 */
template <class F>
[[nodiscard]] VOXEL_INLINE V3<F> multiply(const Sym3<F>& m, V3<F> v) noexcept {
    return {m.xx * v.x + m.xy * v.y + m.xz * v.z,
            m.xy * v.x + m.yy * v.y + m.yz * v.z,
            m.xz * v.x + m.yz * v.y + m.zz * v.z};
}

/**
 * @brief Rotates a vector by a unit quaternion.
 * @param q Unit quaternion.
 * @param v Vector.
 * @return The rotated vector.
 */
template <class F>
[[nodiscard]] VOXEL_INLINE V3<F> rotate(const Q4<F>& q, V3<F> v) noexcept {
    const V3<F> axis{q.x, q.y, q.z};
    const V3<F> t = cross(axis, v) * F(2.0F);
    return v + t * q.w + cross(axis, t);
}

/**
 * @brief Packs a symmetric Basis into six components.
 * @param m Symmetric matrix; only its upper triangle is read.
 * @return The packed matrix.
 */
[[nodiscard]] inline Sym3<float> sym_from_basis(const Basis& m) noexcept {
    return {m.x.x, m.x.y, m.x.z, m.y.y, m.y.z, m.z.z};
}

/**
 * @brief Expands a packed symmetric matrix into a Basis.
 * @param m Packed matrix.
 * @return The full matrix.
 */
[[nodiscard]] inline Basis basis_from_sym(const Sym3<float>& m) noexcept {
    return {{m.xx, m.xy, m.xz}, {m.xy, m.yy, m.yz}, {m.xz, m.yz, m.zz}};
}

/** Per-body velocities and accumulated pose delta, padded to 64 bytes for lane
 * loads. */
struct alignas(16) BodyState {
    Vec3 velocity{};
    float pad_velocity{};
    Vec3 angular_velocity{};
    float pad_angular{};
    Vec3 delta_position{};
    float pad_position{};
    Quat delta_rotation{};
};

static_assert(sizeof(BodyState) == 64);

/** Solver data of one contact point: anchors, effective mass, impulses and
 * lever arm. */
template <class F> struct PointConstraint {
    V3<F> anchor_a{};
    V3<F> anchor_b{};
    F base_separation{};
    F normal_mass{};
    F relative_velocity{};
    F normal_impulse{};
    F total_normal_impulse{};
    F peak_normal_impulse{};
    F lever_arm{};
};

/** Solver data of one contact manifold: bodies, mass properties, softness,
 * friction and up to four points. */
template <class F> struct ContactConstraint {
    std::array<std::uint32_t, simd::width_of<F>> body_a{};
    std::array<std::uint32_t, simd::width_of<F>> body_b{};
    std::array<std::uint32_t, simd::width_of<F>> contact{};
    std::uint32_t point_count{};
    F inverse_mass_a{};
    F inverse_mass_b{};
    Sym3<F> inverse_inertia_a{};
    Sym3<F> inverse_inertia_b{};
    V3<F> normal{};
    V3<F> tangent1{};
    V3<F> tangent2{};
    F bias_rate{};
    F mass_scale{};
    F impulse_scale{};
    F friction{};
    F restitution{};
    F rolling_resistance{};
    std::array<PointConstraint<F>, max_points> points{};
    V3<F> friction_anchor_a{};
    V3<F> friction_anchor_b{};
    F tangent_mass_xx{};
    F tangent_mass_xy{};
    F tangent_mass_yy{};
    F tangent_impulse_x{};
    F tangent_impulse_y{};
    F twist_mass{};
    F twist_impulse{};
    Sym3<F> rolling_mass{};
    V3<F> rolling_impulse{};
};

/**
 * @brief Applies a callable to each component pair of two vectors.
 * @param a First vector.
 * @param b Second vector.
 * @param fn Callable taking one component of each.
 */
template <class A, class B, class Fn> void zip_vec(V3<A>& a, V3<B>& b, Fn& fn) {
    fn(a.x, b.x);
    fn(a.y, b.y);
    fn(a.z, b.z);
}

/**
 * @brief Applies a callable to each component pair of two symmetric matrices.
 * @param a First matrix.
 * @param b Second matrix.
 * @param fn Callable taking one component of each.
 */
template <class A, class B, class Fn>
void zip_sym(Sym3<A>& a, Sym3<B>& b, Fn& fn) {
    fn(a.xx, b.xx);
    fn(a.xy, b.xy);
    fn(a.xz, b.xz);
    fn(a.yy, b.yy);
    fn(a.yz, b.yz);
    fn(a.zz, b.zz);
}

/**
 * @brief Applies a callable to every value field of two constraints, in the
 * same order.
 * @param a First constraint.
 * @param b Second constraint.
 * @param fn Callable taking one field of each; indices and counts are skipped.
 */
template <class A, class B, class Fn>
void zip_constraint_values(ContactConstraint<A>& a, ContactConstraint<B>& b,
                           Fn&& fn) {
    fn(a.inverse_mass_a, b.inverse_mass_a);
    fn(a.inverse_mass_b, b.inverse_mass_b);
    zip_sym(a.inverse_inertia_a, b.inverse_inertia_a, fn);
    zip_sym(a.inverse_inertia_b, b.inverse_inertia_b, fn);
    zip_vec(a.normal, b.normal, fn);
    zip_vec(a.tangent1, b.tangent1, fn);
    zip_vec(a.tangent2, b.tangent2, fn);
    fn(a.bias_rate, b.bias_rate);
    fn(a.mass_scale, b.mass_scale);
    fn(a.impulse_scale, b.impulse_scale);
    fn(a.friction, b.friction);
    fn(a.restitution, b.restitution);
    fn(a.rolling_resistance, b.rolling_resistance);
    for (std::size_t i = 0; i < max_points; ++i) {
        auto& pa = a.points[i];
        auto& pb = b.points[i];
        zip_vec(pa.anchor_a, pb.anchor_a, fn);
        zip_vec(pa.anchor_b, pb.anchor_b, fn);
        fn(pa.base_separation, pb.base_separation);
        fn(pa.normal_mass, pb.normal_mass);
        fn(pa.relative_velocity, pb.relative_velocity);
        fn(pa.normal_impulse, pb.normal_impulse);
        fn(pa.total_normal_impulse, pb.total_normal_impulse);
        fn(pa.peak_normal_impulse, pb.peak_normal_impulse);
        fn(pa.lever_arm, pb.lever_arm);
    }
    zip_vec(a.friction_anchor_a, b.friction_anchor_a, fn);
    zip_vec(a.friction_anchor_b, b.friction_anchor_b, fn);
    fn(a.tangent_mass_xx, b.tangent_mass_xx);
    fn(a.tangent_mass_xy, b.tangent_mass_xy);
    fn(a.tangent_mass_yy, b.tangent_mass_yy);
    fn(a.tangent_impulse_x, b.tangent_impulse_x);
    fn(a.tangent_impulse_y, b.tangent_impulse_y);
    fn(a.twist_mass, b.twist_mass);
    fn(a.twist_impulse, b.twist_impulse);
    zip_sym(a.rolling_mass, b.rolling_mass, fn);
    zip_vec(a.rolling_impulse, b.rolling_impulse, fn);
}

} // namespace voxel::solver
