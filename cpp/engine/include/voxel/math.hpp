#pragma once

#include <array>
#include <cmath>
#include <numbers>

namespace voxel {

/**
 * Two-component float vector.
 */
struct Vec2 {
    float x{};
    float y{};

    /**
     * @brief Compares all members for exact equality.
     */
    [[nodiscard]] constexpr bool
    operator==(const Vec2&) const noexcept = default;
};

/**
 * @brief Adds two vectors component-wise.
 */
[[nodiscard]] constexpr Vec2 operator+(Vec2 a, Vec2 b) noexcept {
    return {a.x + b.x, a.y + b.y};
}

/**
 * @brief Subtracts two vectors component-wise.
 */
[[nodiscard]] constexpr Vec2 operator-(Vec2 a, Vec2 b) noexcept {
    return {a.x - b.x, a.y - b.y};
}

/**
 * @brief Negates a vector.
 */
[[nodiscard]] constexpr Vec2 operator-(Vec2 a) noexcept {
    return {-a.x, -a.y};
}

/**
 * @brief Scales a vector by a scalar.
 */
[[nodiscard]] constexpr Vec2 operator*(Vec2 a, float s) noexcept {
    return {a.x * s, a.y * s};
}

/**
 * @brief Scales a vector by a scalar.
 */
[[nodiscard]] constexpr Vec2 operator*(float s, Vec2 a) noexcept {
    return {a.x * s, a.y * s};
}

/**
 * @brief Divides a vector by a scalar.
 */
[[nodiscard]] constexpr Vec2 operator/(Vec2 a, float s) noexcept {
    return {a.x / s, a.y / s};
}

/**
 * @brief Returns the component-wise minimum.
 */
[[nodiscard]] constexpr Vec2 min(Vec2 a, Vec2 b) noexcept {
    return {a.x < b.x ? a.x : b.x, a.y < b.y ? a.y : b.y};
}

/**
 * @brief Returns the component-wise maximum.
 */
[[nodiscard]] constexpr Vec2 max(Vec2 a, Vec2 b) noexcept {
    return {a.x > b.x ? a.x : b.x, a.y > b.y ? a.y : b.y};
}

/**
 * Axis-aligned 2D rectangle given by position and size.
 */
struct Rect2 {
    Vec2 position{};
    Vec2 size{};

    /**
     * @brief Compares all members for exact equality.
     */
    [[nodiscard]] constexpr bool
    operator==(const Rect2&) const noexcept = default;

    /**
     * @brief Returns the minimum x edge.
     */
    [[nodiscard]] constexpr float left() const noexcept {
        return position.x;
    }
    /**
     * @brief Returns the minimum y edge.
     */
    [[nodiscard]] constexpr float top() const noexcept {
        return position.y;
    }
    /**
     * @brief Returns the maximum x edge.
     */
    [[nodiscard]] constexpr float right() const noexcept {
        return position.x + size.x;
    }
    /**
     * @brief Returns the maximum y edge.
     */
    [[nodiscard]] constexpr float bottom() const noexcept {
        return position.y + size.y;
    }
    /**
     * @brief Returns the corner opposite the position.
     */
    [[nodiscard]] constexpr Vec2 end() const noexcept {
        return position + size;
    }
    /**
     * @brief Returns the centre point.
     */
    [[nodiscard]] constexpr Vec2 center() const noexcept {
        return position + size * 0.5F;
    }
    /**
     * @brief Reports whether a point lies inside; the maximum edges are
     * exclusive.
     * @param point Point to test.
     */
    [[nodiscard]] constexpr bool contains(Vec2 point) const noexcept {
        return point.x >= position.x && point.y >= position.y &&
               point.x < position.x + size.x && point.y < position.y + size.y;
    }
};

/**
 * @brief Returns the overlap of two rectangles, with zero size where they do
 * not overlap.
 */
[[nodiscard]] constexpr Rect2 intersection(const Rect2& a,
                                           const Rect2& b) noexcept {
    const Vec2 lower = max(a.position, b.position);
    const Vec2 upper = min(a.end(), b.end());
    return Rect2{lower, max(upper - lower, Vec2{})};
}

/**
 * @brief Expands a rectangle by an amount on every side.
 * @param rect Rectangle to expand.
 * @param amount Distance added to each edge.
 */
[[nodiscard]] constexpr Rect2 grow(const Rect2& rect, float amount) noexcept {
    return Rect2{rect.position - Vec2{amount, amount},
                 rect.size + Vec2{amount * 2.0F, amount * 2.0F}};
}

/**
 * Three-component float vector.
 */
struct Vec3 {
    float x{};
    float y{};
    float z{};

    /**
     * @brief Compares all members for exact equality.
     */
    [[nodiscard]] constexpr bool
    operator==(const Vec3&) const noexcept = default;
};

/**
 * Linear RGB colour.
 */
struct Color {
    float r{1.0F};
    float g{1.0F};
    float b{1.0F};

    /**
     * @brief Compares all members for exact equality.
     */
    [[nodiscard]] constexpr bool
    operator==(const Color&) const noexcept = default;
};

/**
 * @brief Adds two vectors component-wise.
 */
[[nodiscard]] constexpr Vec3 operator+(Vec3 a, Vec3 b) noexcept {
    return {a.x + b.x, a.y + b.y, a.z + b.z};
}

/**
 * @brief Subtracts two vectors component-wise.
 */
[[nodiscard]] constexpr Vec3 operator-(Vec3 a, Vec3 b) noexcept {
    return {a.x - b.x, a.y - b.y, a.z - b.z};
}

/**
 * @brief Negates a vector.
 */
[[nodiscard]] constexpr Vec3 operator-(Vec3 a) noexcept {
    return {-a.x, -a.y, -a.z};
}

/**
 * @brief Scales a vector by a scalar.
 */
[[nodiscard]] constexpr Vec3 operator*(Vec3 a, float s) noexcept {
    return {a.x * s, a.y * s, a.z * s};
}

/**
 * @brief Scales a vector by a scalar.
 */
[[nodiscard]] constexpr Vec3 operator*(float s, Vec3 a) noexcept {
    return a * s;
}

/**
 * @brief Divides a vector by a scalar.
 */
[[nodiscard]] constexpr Vec3 operator/(Vec3 a, float s) noexcept {
    return {a.x / s, a.y / s, a.z / s};
}

/**
 * @brief Linearly interpolates between two vectors.
 * @param t Blend factor; 0 gives a and 1 gives b.
 */
[[nodiscard]] constexpr Vec3 lerp(Vec3 a, Vec3 b, float t) noexcept {
    return a + (b - a) * t;
}

/**
 * @brief Returns the dot product.
 */
[[nodiscard]] constexpr float dot(Vec3 a, Vec3 b) noexcept {
    return a.x * b.x + a.y * b.y + a.z * b.z;
}

/**
 * @brief Returns the cross product.
 */
[[nodiscard]] constexpr Vec3 cross(Vec3 a, Vec3 b) noexcept {
    return {a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z,
            a.x * b.y - a.y * b.x};
}

/**
 * @brief Returns the Euclidean length.
 */
[[nodiscard]] inline float length(Vec3 a) noexcept {
    return std::sqrt(dot(a, a));
}

/**
 * @brief Returns the vector scaled to unit length; a zero vector is not
 * guarded.
 */
[[nodiscard]] inline Vec3 normalize(Vec3 a) noexcept {
    return a / length(a);
}

/**
 * @brief Converts degrees to radians.
 */
[[nodiscard]] constexpr float radians(float degrees) noexcept {
    return degrees * (std::numbers::pi_v<float> / 180.0F);
}

/**
 * @brief Converts radians to degrees.
 */
[[nodiscard]] constexpr float degrees(float radians) noexcept {
    return radians * (180.0F / std::numbers::pi_v<float>);
}

/**
 * World up direction, +y.
 */
inline constexpr Vec3 world_up{0.0F, 1.0F, 0.0F};

/**
 * 4x4 float matrix stored column-major.
 */
struct Mat4 {
    std::array<float, 16> m{};
};

/**
 * @brief Returns the identity matrix.
 */
[[nodiscard]] constexpr Mat4 identity() noexcept {
    Mat4 result{};
    result.m[0] = 1.0F;
    result.m[5] = 1.0F;
    result.m[10] = 1.0F;
    result.m[15] = 1.0F;
    return result;
}

/**
 * @brief Multiplies two matrices; the result applies b first, then a.
 */
[[nodiscard]] Mat4 operator*(const Mat4& a, const Mat4& b) noexcept;
/**
 * @brief Returns the inverse of a matrix, or identity if it is singular.
 */
[[nodiscard]] Mat4 inverse(const Mat4& matrix) noexcept;
/**
 * @brief Transforms a point by a matrix and divides by the resulting w.
 */
[[nodiscard]] Vec3 transform_point(const Mat4& matrix, Vec3 point) noexcept;

/**
 * Three basis vectors forming a 3x3 matrix by columns.
 */
struct Basis {
    Vec3 x{1.0F, 0.0F, 0.0F};
    Vec3 y{0.0F, 1.0F, 0.0F};
    Vec3 z{0.0F, 0.0F, 1.0F};

    /**
     * @brief Compares all members for exact equality.
     */
    [[nodiscard]] constexpr bool
    operator==(const Basis&) const noexcept = default;
};

/**
 * @brief Transforms a vector by a basis.
 */
[[nodiscard]] constexpr Vec3 operator*(const Basis& basis, Vec3 v) noexcept {
    return basis.x * v.x + basis.y * v.y + basis.z * v.z;
}

/**
 * @brief Returns the transposed basis.
 */
[[nodiscard]] constexpr Basis transposed(const Basis& basis) noexcept {
    return {{basis.x.x, basis.y.x, basis.z.x},
            {basis.x.y, basis.y.y, basis.z.y},
            {basis.x.z, basis.y.z, basis.z.z}};
}

/**
 * @brief Adds two bases column-wise.
 */
[[nodiscard]] constexpr Basis operator+(const Basis& a,
                                        const Basis& b) noexcept {
    return {a.x + b.x, a.y + b.y, a.z + b.z};
}

/**
 * @brief Subtracts two bases column-wise.
 */
[[nodiscard]] constexpr Basis operator-(const Basis& a,
                                        const Basis& b) noexcept {
    return {a.x - b.x, a.y - b.y, a.z - b.z};
}

/**
 * @brief Scales every column by a scalar.
 */
[[nodiscard]] constexpr Basis operator*(const Basis& a, float s) noexcept {
    return {a.x * s, a.y * s, a.z * s};
}

/**
 * @brief Composes two bases; the result applies b first, then a.
 */
[[nodiscard]] constexpr Basis operator*(const Basis& a,
                                        const Basis& b) noexcept {
    return {a * b.x, a * b.y, a * b.z};
}

/**
 * @brief Returns the identity basis scaled uniformly by s.
 */
[[nodiscard]] constexpr Basis scaled_identity(float s) noexcept {
    return {{s, 0.0F, 0.0F}, {0.0F, s, 0.0F}, {0.0F, 0.0F, s}};
}

/**
 * @brief Returns the outer product a * transpose(b).
 */
[[nodiscard]] constexpr Basis outer(Vec3 a, Vec3 b) noexcept {
    return {a * b.x, a * b.y, a * b.z};
}

/**
 * @brief Returns the determinant of a basis.
 */
[[nodiscard]] constexpr float determinant(const Basis& basis) noexcept {
    return dot(basis.x, cross(basis.y, basis.z));
}

/**
 * @brief Returns the inverse of a basis, or the identity if it is singular.
 */
[[nodiscard]] Basis inverse(const Basis& basis) noexcept;

/**
 * Rotation quaternion with identity default.
 */
struct Quat {
    float x{};
    float y{};
    float z{};
    float w{1.0F};

    /**
     * @brief Compares all members for exact equality.
     */
    [[nodiscard]] constexpr bool
    operator==(const Quat&) const noexcept = default;
};

/**
 * @brief Composes two rotations; the result applies b first, then a.
 */
[[nodiscard]] constexpr Quat operator*(Quat a, Quat b) noexcept {
    return {a.w * b.x + a.x * b.w + a.y * b.z - a.z * b.y,
            a.w * b.y - a.x * b.z + a.y * b.w + a.z * b.x,
            a.w * b.z + a.x * b.y - a.y * b.x + a.z * b.w,
            a.w * b.w - a.x * b.x - a.y * b.y - a.z * b.z};
}

/**
 * @brief Returns the conjugate, the inverse for a unit quaternion.
 */
[[nodiscard]] constexpr Quat conjugate(Quat q) noexcept {
    return {-q.x, -q.y, -q.z, q.w};
}

/**
 * @brief Returns the four-component dot product.
 */
[[nodiscard]] constexpr float dot(Quat a, Quat b) noexcept {
    return a.x * b.x + a.y * b.y + a.z * b.z + a.w * b.w;
}

/**
 * @brief Returns the quaternion scaled to unit length, or identity if its
 * length is zero.
 */
[[nodiscard]] Quat normalize(Quat q) noexcept;
/**
 * @brief Rotates a vector by a unit quaternion.
 */
[[nodiscard]] Vec3 rotate(Quat q, Vec3 v) noexcept;
/**
 * @brief Builds a rotation about an axis.
 * @param axis Rotation axis; need not be normalized.
 * @param radians Angle in radians.
 */
[[nodiscard]] Quat quat_from_axis_angle(Vec3 axis, float radians) noexcept;
/**
 * @brief Converts a rotation basis to a unit quaternion.
 */
[[nodiscard]] Quat quat_from_basis(const Basis& basis) noexcept;
/**
 * @brief Converts a unit quaternion to a rotation basis.
 */
[[nodiscard]] Basis basis_from_quat(Quat q) noexcept;
/**
 * @brief Returns the column lengths, with x negated when the basis is mirrored.
 */
[[nodiscard]] Vec3 basis_scale(const Basis& basis) noexcept;
/**
 * @brief Returns the rotation of a basis with its scale removed.
 */
[[nodiscard]] Quat basis_rotation(const Basis& basis) noexcept;
/**
 * @brief Builds a basis from a rotation and per-axis scale applied to its
 * columns.
 */
[[nodiscard]] Basis basis_from_rotation_scale(Quat rotation,
                                              Vec3 scale) noexcept;
/**
 * @brief Advances a rotation by an angular displacement.
 * @param q Current rotation.
 * @param angular_delta Axis-angle displacement in radians, in world space.
 */
[[nodiscard]] Quat integrate_rotation(Quat q, Vec3 angular_delta) noexcept;
/**
 * @brief Spherically interpolates by the shortest arc, falling back to
 * normalized linear interpolation for close rotations.
 * @param t Blend factor; 0 gives a and 1 gives b.
 */
[[nodiscard]] Quat slerp(Quat a, Quat b, float t) noexcept;

/**
 * Affine transform of a basis and an origin.
 */
struct Transform {
    Basis basis{};
    Vec3 origin{};

    /**
     * @brief Compares all members for exact equality.
     */
    [[nodiscard]] constexpr bool
    operator==(const Transform&) const noexcept = default;
};

/**
 * @brief Composes two transforms; the result applies b first, then a.
 */
[[nodiscard]] constexpr Transform operator*(const Transform& a,
                                            const Transform& b) noexcept {
    return {a.basis * b.basis, a.basis * b.origin + a.origin};
}

/**
 * Rigid position and rotation without scale.
 */
struct Pose {
    Vec3 position{};
    Quat rotation{};

    /**
     * @brief Compares all members for exact equality.
     */
    [[nodiscard]] constexpr bool
    operator==(const Pose&) const noexcept = default;
};

/**
 * @brief Converts a pose to a transform.
 */
[[nodiscard]] Transform to_transform(const Pose& pose) noexcept;
/**
 * @brief Interpolates position linearly and rotation spherically.
 * @param t Blend factor; 0 gives a and 1 gives b.
 */
[[nodiscard]] Pose interpolate(const Pose& a, const Pose& b, float t) noexcept;

/**
 * Axis-aligned bounding box given by its minimum and maximum corners.
 */
struct Aabb {
    Vec3 min{};
    Vec3 max{};
};

/**
 * @brief Reports whether two boxes overlap, touching included.
 */
[[nodiscard]] constexpr bool overlaps(const Aabb& a, const Aabb& b) noexcept {
    return a.min.x <= b.max.x && a.max.x >= b.min.x && a.min.y <= b.max.y &&
           a.max.y >= b.min.y && a.min.z <= b.max.z && a.max.z >= b.min.z;
}

/**
 * @brief Reports whether outer fully contains inner.
 */
[[nodiscard]] constexpr bool contains(const Aabb& outer,
                                      const Aabb& inner) noexcept {
    return outer.min.x <= inner.min.x && outer.min.y <= inner.min.y &&
           outer.min.z <= inner.min.z && outer.max.x >= inner.max.x &&
           outer.max.y >= inner.max.y && outer.max.z >= inner.max.z;
}

/**
 * @brief Returns the component-wise minimum.
 */
[[nodiscard]] constexpr Vec3 min(Vec3 a, Vec3 b) noexcept {
    return {a.x < b.x ? a.x : b.x, a.y < b.y ? a.y : b.y,
            a.z < b.z ? a.z : b.z};
}

/**
 * @brief Returns the component-wise maximum.
 */
[[nodiscard]] constexpr Vec3 max(Vec3 a, Vec3 b) noexcept {
    return {a.x > b.x ? a.x : b.x, a.y > b.y ? a.y : b.y,
            a.z > b.z ? a.z : b.z};
}

/**
 * @brief Returns the component-wise absolute value.
 */
[[nodiscard]] constexpr Vec3 abs(Vec3 a) noexcept {
    return {a.x < 0.0F ? -a.x : a.x, a.y < 0.0F ? -a.y : a.y,
            a.z < 0.0F ? -a.z : a.z};
}

/**
 * @brief Returns the smallest box containing both.
 */
[[nodiscard]] constexpr Aabb merge(const Aabb& a, const Aabb& b) noexcept {
    return {min(a.min, b.min), max(a.max, b.max)};
}

/**
 * @brief Expands a box by a margin on every side.
 * @param box Box to expand.
 * @param margin Distance added to each face.
 */
[[nodiscard]] constexpr Aabb grow(const Aabb& box, float margin) noexcept {
    const Vec3 m{margin, margin, margin};
    return {box.min - m, box.max + m};
}

/**
 * @brief Returns the total surface area of a box.
 */
[[nodiscard]] constexpr float surface_area(const Aabb& box) noexcept {
    const Vec3 d = box.max - box.min;
    return 2.0F * (d.x * d.y + d.y * d.z + d.z * d.x);
}

/**
 * @brief Returns the centre of a box.
 */
[[nodiscard]] constexpr Vec3 center(const Aabb& box) noexcept {
    return (box.min + box.max) * 0.5F;
}

/**
 * Near and far clip distances in meters.
 */
struct ClipRange {
    float z_near{0.05F};
    float z_far{4000.0F};
};

/**
 * @brief Builds a transform at eye whose negative z axis faces the target.
 * @param eye Position of the transform.
 * @param target Point to face.
 * @param up Up reference.
 */
[[nodiscard]] Transform looking_at(Vec3 eye, Vec3 target,
                                   Vec3 up = world_up) noexcept;
/**
 * @brief Inverts a transform whose basis is orthonormal by transposing it.
 */
[[nodiscard]] Transform
inverse_orthonormal(const Transform& transform) noexcept;
/**
 * @brief Converts a transform to a column-major matrix.
 */
[[nodiscard]] Mat4 to_mat4(const Transform& transform) noexcept;

/**
 * @brief Transforms a point by a transform.
 */
[[nodiscard]] constexpr Vec3 transform_point(const Transform& transform,
                                             Vec3 point) noexcept {
    return transform.basis * point + transform.origin;
}

} // namespace voxel
