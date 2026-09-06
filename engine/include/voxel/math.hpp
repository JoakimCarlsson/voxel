#pragma once

#include <array>
#include <cmath>
#include <numbers>

namespace voxel {

struct Vec2 {
    float x{};
    float y{};
};

struct Vec3 {
    float x{};
    float y{};
    float z{};

    [[nodiscard]] constexpr bool
    operator==(const Vec3&) const noexcept = default;
};

struct Color {
    float r{1.0F};
    float g{1.0F};
    float b{1.0F};
};

[[nodiscard]] constexpr Vec3 operator+(Vec3 a, Vec3 b) noexcept {
    return {a.x + b.x, a.y + b.y, a.z + b.z};
}

[[nodiscard]] constexpr Vec3 operator-(Vec3 a, Vec3 b) noexcept {
    return {a.x - b.x, a.y - b.y, a.z - b.z};
}

[[nodiscard]] constexpr Vec3 operator-(Vec3 a) noexcept {
    return {-a.x, -a.y, -a.z};
}

[[nodiscard]] constexpr Vec3 operator*(Vec3 a, float s) noexcept {
    return {a.x * s, a.y * s, a.z * s};
}

[[nodiscard]] constexpr Vec3 operator*(float s, Vec3 a) noexcept {
    return a * s;
}

[[nodiscard]] constexpr Vec3 operator/(Vec3 a, float s) noexcept {
    return {a.x / s, a.y / s, a.z / s};
}

[[nodiscard]] constexpr float dot(Vec3 a, Vec3 b) noexcept {
    return a.x * b.x + a.y * b.y + a.z * b.z;
}

[[nodiscard]] constexpr Vec3 cross(Vec3 a, Vec3 b) noexcept {
    return {a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z,
            a.x * b.y - a.y * b.x};
}

[[nodiscard]] inline float length(Vec3 a) noexcept {
    return std::sqrt(dot(a, a));
}

[[nodiscard]] inline Vec3 normalize(Vec3 a) noexcept {
    return a / length(a);
}

[[nodiscard]] constexpr float radians(float degrees) noexcept {
    return degrees * (std::numbers::pi_v<float> / 180.0F);
}

[[nodiscard]] constexpr float degrees(float radians) noexcept {
    return radians * (180.0F / std::numbers::pi_v<float>);
}

inline constexpr Vec3 world_up{0.0F, 1.0F, 0.0F};

struct Mat4 {
    std::array<float, 16> m{};
};

[[nodiscard]] constexpr Mat4 identity() noexcept {
    Mat4 result{};
    result.m[0] = 1.0F;
    result.m[5] = 1.0F;
    result.m[10] = 1.0F;
    result.m[15] = 1.0F;
    return result;
}

[[nodiscard]] Mat4 operator*(const Mat4& a, const Mat4& b) noexcept;
[[nodiscard]] Mat4 inverse(const Mat4& matrix) noexcept;
[[nodiscard]] Vec3 transform_point(const Mat4& matrix, Vec3 point) noexcept;

struct Basis {
    Vec3 x{1.0F, 0.0F, 0.0F};
    Vec3 y{0.0F, 1.0F, 0.0F};
    Vec3 z{0.0F, 0.0F, 1.0F};
};

[[nodiscard]] constexpr Vec3 operator*(const Basis& basis, Vec3 v) noexcept {
    return basis.x * v.x + basis.y * v.y + basis.z * v.z;
}

[[nodiscard]] constexpr Basis transposed(const Basis& basis) noexcept {
    return {{basis.x.x, basis.y.x, basis.z.x},
            {basis.x.y, basis.y.y, basis.z.y},
            {basis.x.z, basis.y.z, basis.z.z}};
}

struct Transform {
    Basis basis{};
    Vec3 origin{};
};

struct ClipRange {
    float z_near{0.05F};
    float z_far{4000.0F};
};

[[nodiscard]] Transform looking_at(Vec3 eye, Vec3 target,
                                   Vec3 up = world_up) noexcept;
[[nodiscard]] Transform
inverse_orthonormal(const Transform& transform) noexcept;
[[nodiscard]] Mat4 to_mat4(const Transform& transform) noexcept;

[[nodiscard]] constexpr Vec3 transform_point(const Transform& transform,
                                             Vec3 point) noexcept {
    return transform.basis * point + transform.origin;
}

} // namespace voxel
