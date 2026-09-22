#pragma once

#include <array>
#include <cmath>
#include <numbers>

namespace voxel {

struct Vec2 {
    float x{};
    float y{};

    [[nodiscard]] constexpr bool
    operator==(const Vec2&) const noexcept = default;
};

[[nodiscard]] constexpr Vec2 operator+(Vec2 a, Vec2 b) noexcept {
    return {a.x + b.x, a.y + b.y};
}

[[nodiscard]] constexpr Vec2 operator-(Vec2 a, Vec2 b) noexcept {
    return {a.x - b.x, a.y - b.y};
}

[[nodiscard]] constexpr Vec2 operator-(Vec2 a) noexcept {
    return {-a.x, -a.y};
}

[[nodiscard]] constexpr Vec2 operator*(Vec2 a, float s) noexcept {
    return {a.x * s, a.y * s};
}

[[nodiscard]] constexpr Vec2 operator*(float s, Vec2 a) noexcept {
    return {a.x * s, a.y * s};
}

[[nodiscard]] constexpr Vec2 operator/(Vec2 a, float s) noexcept {
    return {a.x / s, a.y / s};
}

[[nodiscard]] constexpr Vec2 min(Vec2 a, Vec2 b) noexcept {
    return {a.x < b.x ? a.x : b.x, a.y < b.y ? a.y : b.y};
}

[[nodiscard]] constexpr Vec2 max(Vec2 a, Vec2 b) noexcept {
    return {a.x > b.x ? a.x : b.x, a.y > b.y ? a.y : b.y};
}

struct Rect2 {
    Vec2 position{};
    Vec2 size{};

    [[nodiscard]] constexpr bool
    operator==(const Rect2&) const noexcept = default;

    [[nodiscard]] constexpr float left() const noexcept {
        return position.x;
    }
    [[nodiscard]] constexpr float top() const noexcept {
        return position.y;
    }
    [[nodiscard]] constexpr float right() const noexcept {
        return position.x + size.x;
    }
    [[nodiscard]] constexpr float bottom() const noexcept {
        return position.y + size.y;
    }
    [[nodiscard]] constexpr Vec2 end() const noexcept {
        return position + size;
    }
    [[nodiscard]] constexpr Vec2 center() const noexcept {
        return position + size * 0.5F;
    }
    [[nodiscard]] constexpr bool contains(Vec2 point) const noexcept {
        return point.x >= position.x && point.y >= position.y &&
               point.x < position.x + size.x && point.y < position.y + size.y;
    }
};

[[nodiscard]] constexpr Rect2 intersection(const Rect2& a,
                                           const Rect2& b) noexcept {
    const Vec2 lower = max(a.position, b.position);
    const Vec2 upper = min(a.end(), b.end());
    return Rect2{lower, max(upper - lower, Vec2{})};
}

[[nodiscard]] constexpr Rect2 grow(const Rect2& rect, float amount) noexcept {
    return Rect2{rect.position - Vec2{amount, amount},
                 rect.size + Vec2{amount * 2.0F, amount * 2.0F}};
}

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

    [[nodiscard]] constexpr bool
    operator==(const Color&) const noexcept = default;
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

[[nodiscard]] constexpr Vec3 lerp(Vec3 a, Vec3 b, float t) noexcept {
    return a + (b - a) * t;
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

    [[nodiscard]] constexpr bool
    operator==(const Basis&) const noexcept = default;
};

[[nodiscard]] constexpr Vec3 operator*(const Basis& basis, Vec3 v) noexcept {
    return basis.x * v.x + basis.y * v.y + basis.z * v.z;
}

[[nodiscard]] constexpr Basis transposed(const Basis& basis) noexcept {
    return {{basis.x.x, basis.y.x, basis.z.x},
            {basis.x.y, basis.y.y, basis.z.y},
            {basis.x.z, basis.y.z, basis.z.z}};
}

[[nodiscard]] constexpr Basis operator+(const Basis& a,
                                        const Basis& b) noexcept {
    return {a.x + b.x, a.y + b.y, a.z + b.z};
}

[[nodiscard]] constexpr Basis operator-(const Basis& a,
                                        const Basis& b) noexcept {
    return {a.x - b.x, a.y - b.y, a.z - b.z};
}

[[nodiscard]] constexpr Basis operator*(const Basis& a, float s) noexcept {
    return {a.x * s, a.y * s, a.z * s};
}

[[nodiscard]] constexpr Basis operator*(const Basis& a,
                                        const Basis& b) noexcept {
    return {a * b.x, a * b.y, a * b.z};
}

[[nodiscard]] constexpr Basis scaled_identity(float s) noexcept {
    return {{s, 0.0F, 0.0F}, {0.0F, s, 0.0F}, {0.0F, 0.0F, s}};
}

[[nodiscard]] constexpr Basis outer(Vec3 a, Vec3 b) noexcept {
    return {a * b.x, a * b.y, a * b.z};
}

[[nodiscard]] constexpr float determinant(const Basis& basis) noexcept {
    return dot(basis.x, cross(basis.y, basis.z));
}

[[nodiscard]] Basis inverse(const Basis& basis) noexcept;

struct Quat {
    float x{};
    float y{};
    float z{};
    float w{1.0F};

    [[nodiscard]] constexpr bool
    operator==(const Quat&) const noexcept = default;
};

[[nodiscard]] constexpr Quat operator*(Quat a, Quat b) noexcept {
    return {a.w * b.x + a.x * b.w + a.y * b.z - a.z * b.y,
            a.w * b.y - a.x * b.z + a.y * b.w + a.z * b.x,
            a.w * b.z + a.x * b.y - a.y * b.x + a.z * b.w,
            a.w * b.w - a.x * b.x - a.y * b.y - a.z * b.z};
}

[[nodiscard]] constexpr Quat conjugate(Quat q) noexcept {
    return {-q.x, -q.y, -q.z, q.w};
}

[[nodiscard]] constexpr float dot(Quat a, Quat b) noexcept {
    return a.x * b.x + a.y * b.y + a.z * b.z + a.w * b.w;
}

[[nodiscard]] Quat normalize(Quat q) noexcept;
[[nodiscard]] Vec3 rotate(Quat q, Vec3 v) noexcept;
[[nodiscard]] Quat quat_from_axis_angle(Vec3 axis, float radians) noexcept;
[[nodiscard]] Quat quat_from_basis(const Basis& basis) noexcept;
[[nodiscard]] Basis basis_from_quat(Quat q) noexcept;
[[nodiscard]] Vec3 basis_scale(const Basis& basis) noexcept;
[[nodiscard]] Quat basis_rotation(const Basis& basis) noexcept;
[[nodiscard]] Basis basis_from_rotation_scale(Quat rotation,
                                              Vec3 scale) noexcept;
[[nodiscard]] Quat integrate_rotation(Quat q, Vec3 angular_delta) noexcept;
[[nodiscard]] Quat slerp(Quat a, Quat b, float t) noexcept;

struct Transform {
    Basis basis{};
    Vec3 origin{};

    [[nodiscard]] constexpr bool
    operator==(const Transform&) const noexcept = default;
};

[[nodiscard]] constexpr Transform operator*(const Transform& a,
                                            const Transform& b) noexcept {
    return {a.basis * b.basis, a.basis * b.origin + a.origin};
}

struct Pose {
    Vec3 position{};
    Quat rotation{};

    [[nodiscard]] constexpr bool
    operator==(const Pose&) const noexcept = default;
};

[[nodiscard]] Transform to_transform(const Pose& pose) noexcept;
[[nodiscard]] Pose interpolate(const Pose& a, const Pose& b, float t) noexcept;

struct Aabb {
    Vec3 min{};
    Vec3 max{};
};

[[nodiscard]] constexpr bool overlaps(const Aabb& a, const Aabb& b) noexcept {
    return a.min.x <= b.max.x && a.max.x >= b.min.x && a.min.y <= b.max.y &&
           a.max.y >= b.min.y && a.min.z <= b.max.z && a.max.z >= b.min.z;
}

[[nodiscard]] constexpr bool contains(const Aabb& outer,
                                      const Aabb& inner) noexcept {
    return outer.min.x <= inner.min.x && outer.min.y <= inner.min.y &&
           outer.min.z <= inner.min.z && outer.max.x >= inner.max.x &&
           outer.max.y >= inner.max.y && outer.max.z >= inner.max.z;
}

[[nodiscard]] constexpr Vec3 min(Vec3 a, Vec3 b) noexcept {
    return {a.x < b.x ? a.x : b.x, a.y < b.y ? a.y : b.y,
            a.z < b.z ? a.z : b.z};
}

[[nodiscard]] constexpr Vec3 max(Vec3 a, Vec3 b) noexcept {
    return {a.x > b.x ? a.x : b.x, a.y > b.y ? a.y : b.y,
            a.z > b.z ? a.z : b.z};
}

[[nodiscard]] constexpr Vec3 abs(Vec3 a) noexcept {
    return {a.x < 0.0F ? -a.x : a.x, a.y < 0.0F ? -a.y : a.y,
            a.z < 0.0F ? -a.z : a.z};
}

[[nodiscard]] constexpr Aabb merge(const Aabb& a, const Aabb& b) noexcept {
    return {min(a.min, b.min), max(a.max, b.max)};
}

[[nodiscard]] constexpr Aabb grow(const Aabb& box, float margin) noexcept {
    const Vec3 m{margin, margin, margin};
    return {box.min - m, box.max + m};
}

[[nodiscard]] constexpr float surface_area(const Aabb& box) noexcept {
    const Vec3 d = box.max - box.min;
    return 2.0F * (d.x * d.y + d.y * d.z + d.z * d.x);
}

[[nodiscard]] constexpr Vec3 center(const Aabb& box) noexcept {
    return (box.min + box.max) * 0.5F;
}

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
