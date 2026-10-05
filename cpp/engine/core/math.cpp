#include "core/math_bridge.hpp"

#include <array>
#include <voxel/math.hpp>

namespace voxel {

Mat4 operator*(const Mat4& a, const Mat4& b) noexcept {
    Mat4 result{};
    voxel_mat4_multiply(a.m.data(), b.m.data(), result.m.data());
    return result;
}

Mat4 inverse(const Mat4& matrix) noexcept {
    Mat4 result{};
    voxel_mat4_inverse(matrix.m.data(), result.m.data());
    return result;
}

Vec3 transform_point(const Mat4& matrix, Vec3 point) noexcept {
    const std::array<float, 3> input{point.x, point.y, point.z};
    std::array<float, 3> output{};
    voxel_mat4_transform_point(matrix.m.data(), input.data(), output.data());
    return {output[0], output[1], output[2]};
}

Basis inverse(const Basis& basis) noexcept {
    const Vec3 r0 = cross(basis.y, basis.z);
    const Vec3 r1 = cross(basis.z, basis.x);
    const Vec3 r2 = cross(basis.x, basis.y);
    const float det = dot(basis.x, r0);
    if (det == 0.0F) {
        return Basis{};
    }
    const float scale = 1.0F / det;
    return transposed(Basis{r0 * scale, r1 * scale, r2 * scale});
}

Quat normalize(Quat q) noexcept {
    const float len = std::sqrt(dot(q, q));
    if (len <= 0.0F) {
        return Quat{};
    }
    const float inv = 1.0F / len;
    return {q.x * inv, q.y * inv, q.z * inv, q.w * inv};
}

Vec3 rotate(Quat q, Vec3 v) noexcept {
    const Vec3 u{q.x, q.y, q.z};
    const Vec3 t = cross(u, v) * 2.0F;
    return v + t * q.w + cross(u, t);
}

Quat quat_from_axis_angle(Vec3 axis, float radians) noexcept {
    const float half = radians * 0.5F;
    const Vec3 n = normalize(axis) * std::sin(half);
    return {n.x, n.y, n.z, std::cos(half)};
}

Vec3 basis_scale(const Basis& basis) noexcept {
    const Vec3 scale{length(basis.x), length(basis.y), length(basis.z)};
    return determinant(basis) < 0.0F ? Vec3{-scale.x, scale.y, scale.z} : scale;
}

Quat basis_rotation(const Basis& basis) noexcept {
    const Vec3 scale = basis_scale(basis);
    return quat_from_basis(
        Basis{scale.x != 0.0F ? basis.x / scale.x : Vec3{1.0F, 0.0F, 0.0F},
              scale.y != 0.0F ? basis.y / scale.y : Vec3{0.0F, 1.0F, 0.0F},
              scale.z != 0.0F ? basis.z / scale.z : Vec3{0.0F, 0.0F, 1.0F}});
}

Basis basis_from_rotation_scale(Quat rotation, Vec3 scale) noexcept {
    const Basis basis = basis_from_quat(rotation);
    return Basis{basis.x * scale.x, basis.y * scale.y, basis.z * scale.z};
}

Quat quat_from_basis(const Basis& b) noexcept {
    const float trace = b.x.x + b.y.y + b.z.z;
    Quat q{};
    if (trace > 0.0F) {
        const float s = std::sqrt(trace + 1.0F) * 2.0F;
        q.w = 0.25F * s;
        q.x = (b.y.z - b.z.y) / s;
        q.y = (b.z.x - b.x.z) / s;
        q.z = (b.x.y - b.y.x) / s;
    } else if (b.x.x > b.y.y && b.x.x > b.z.z) {
        const float s = std::sqrt(1.0F + b.x.x - b.y.y - b.z.z) * 2.0F;
        q.w = (b.y.z - b.z.y) / s;
        q.x = 0.25F * s;
        q.y = (b.y.x + b.x.y) / s;
        q.z = (b.z.x + b.x.z) / s;
    } else if (b.y.y > b.z.z) {
        const float s = std::sqrt(1.0F + b.y.y - b.x.x - b.z.z) * 2.0F;
        q.w = (b.z.x - b.x.z) / s;
        q.x = (b.y.x + b.x.y) / s;
        q.y = 0.25F * s;
        q.z = (b.z.y + b.y.z) / s;
    } else {
        const float s = std::sqrt(1.0F + b.z.z - b.x.x - b.y.y) * 2.0F;
        q.w = (b.x.y - b.y.x) / s;
        q.x = (b.z.x + b.x.z) / s;
        q.y = (b.z.y + b.y.z) / s;
        q.z = 0.25F * s;
    }
    return normalize(q);
}

Basis basis_from_quat(Quat q) noexcept {
    const float xx = q.x * q.x;
    const float yy = q.y * q.y;
    const float zz = q.z * q.z;
    const float xy = q.x * q.y;
    const float xz = q.x * q.z;
    const float yz = q.y * q.z;
    const float wx = q.w * q.x;
    const float wy = q.w * q.y;
    const float wz = q.w * q.z;
    return {{1.0F - 2.0F * (yy + zz), 2.0F * (xy + wz), 2.0F * (xz - wy)},
            {2.0F * (xy - wz), 1.0F - 2.0F * (xx + zz), 2.0F * (yz + wx)},
            {2.0F * (xz + wy), 2.0F * (yz - wx), 1.0F - 2.0F * (xx + yy)}};
}

Quat integrate_rotation(Quat q, Vec3 angular_delta) noexcept {
    const Quat omega{angular_delta.x, angular_delta.y, angular_delta.z, 0.0F};
    const Quat derivative = omega * q;
    return normalize(Quat{q.x + 0.5F * derivative.x, q.y + 0.5F * derivative.y,
                          q.z + 0.5F * derivative.z,
                          q.w + 0.5F * derivative.w});
}

Quat slerp(Quat a, Quat b, float t) noexcept {
    float cosine = dot(a, b);
    Quat target = b;
    if (cosine < 0.0F) {
        target = Quat{-b.x, -b.y, -b.z, -b.w};
        cosine = -cosine;
    }
    constexpr float linear_threshold = 0.9995F;
    if (cosine > linear_threshold) {
        return normalize(
            Quat{a.x + (target.x - a.x) * t, a.y + (target.y - a.y) * t,
                 a.z + (target.z - a.z) * t, a.w + (target.w - a.w) * t});
    }
    const float angle = std::acos(cosine);
    const float sine = std::sin(angle);
    const float from = std::sin((1.0F - t) * angle) / sine;
    const float to = std::sin(t * angle) / sine;
    return normalize(
        Quat{a.x * from + target.x * to, a.y * from + target.y * to,
             a.z * from + target.z * to, a.w * from + target.w * to});
}

Transform to_transform(const Pose& pose) noexcept {
    return Transform{basis_from_quat(pose.rotation), pose.position};
}

Pose interpolate(const Pose& a, const Pose& b, float t) noexcept {
    return Pose{lerp(a.position, b.position, t),
                slerp(a.rotation, b.rotation, t)};
}

Transform looking_at(Vec3 eye, Vec3 target, Vec3 up) noexcept {
    const Vec3 back = normalize(eye - target);
    const Vec3 right = normalize(cross(up, eye - target));
    const Vec3 true_up = cross(back, right);
    return Transform{Basis{right, true_up, back}, eye};
}

Transform inverse_orthonormal(const Transform& transform) noexcept {
    const Basis inverse_basis = transposed(transform.basis);
    return Transform{inverse_basis, -(inverse_basis * transform.origin)};
}

Mat4 to_mat4(const Transform& transform) noexcept {
    Mat4 result = identity();
    result.m[0] = transform.basis.x.x;
    result.m[1] = transform.basis.x.y;
    result.m[2] = transform.basis.x.z;
    result.m[4] = transform.basis.y.x;
    result.m[5] = transform.basis.y.y;
    result.m[6] = transform.basis.y.z;
    result.m[8] = transform.basis.z.x;
    result.m[9] = transform.basis.z.y;
    result.m[10] = transform.basis.z.z;
    result.m[12] = transform.origin.x;
    result.m[13] = transform.origin.y;
    result.m[14] = transform.origin.z;
    return result;
}

} // namespace voxel
