#include <algorithm>
#include <cmath>
#include <voxel/camera.hpp>

namespace voxel {

namespace {

/** Limits applied by the camera setters and unprojection. */
constexpr float min_fov_degrees = 1.0F;
constexpr float max_fov_degrees = 179.0F;
constexpr float min_size = 0.001F;
constexpr float min_z_near = 0.001F;
constexpr float unproject_epsilon = 1e-6F;

/**
 * @brief Gram-Schmidt orthonormalizes a basis, keeping its x axis direction and
 * the plane of x and y.
 * @param basis Basis to correct.
 * @return Right-handed orthonormal basis.
 */
[[nodiscard]] Basis orthonormalized(const Basis& basis) noexcept {
    const Vec3 x = normalize(basis.x);
    const Vec3 y = normalize(basis.y - x * dot(basis.y, x));
    const Vec3 z = cross(x, y);
    return Basis{x, y, z};
}

/**
 * @brief Converts a horizontal field of view to a vertical one.
 * @param fov_x_degrees Horizontal field of view in degrees.
 * @param aspect Width divided by height.
 * @return Vertical field of view in degrees.
 */
[[nodiscard]] float fov_y_from_fov_x(float fov_x_degrees,
                                     float aspect) noexcept {
    return degrees(2.0F *
                   std::atan(std::tan(radians(fov_x_degrees) * 0.5F) / aspect));
}

} // namespace

void Camera::set_perspective(float fov_y_degrees, ClipRange clip) noexcept {
    mode_ = ProjectionMode::Perspective;
    set_fov_degrees(fov_y_degrees);
    set_clip_range(clip);
}

void Camera::set_orthographic(float size, ClipRange clip) noexcept {
    mode_ = ProjectionMode::Orthographic;
    set_size(size);
    set_clip_range(clip);
}

void Camera::set_fov_degrees(float fov_y_degrees) noexcept {
    fov_degrees_ = std::clamp(fov_y_degrees, min_fov_degrees, max_fov_degrees);
}

void Camera::set_size(float size) noexcept {
    size_ = std::max(size, min_size);
}

void Camera::set_clip_range(ClipRange clip) noexcept {
    clip_.z_near = std::max(clip.z_near, min_z_near);
    clip_.z_far = std::max(clip.z_far, clip_.z_near + min_z_near);
}

void Camera::set_z_near(float z_near) noexcept {
    set_clip_range(ClipRange{z_near, clip_.z_far});
}

void Camera::set_z_far(float z_far) noexcept {
    set_clip_range(ClipRange{clip_.z_near, z_far});
}

void Camera::look_at(Vec3 target, Vec3 up) noexcept {
    transform_ = looking_at(transform_.origin, target, up);
}

void Camera::look_at_from(Vec3 position, Vec3 target, Vec3 up) noexcept {
    transform_ = looking_at(position, target, up);
}

Transform Camera::camera_transform() const noexcept {
    const Basis basis = orthonormalized(transform_.basis);
    const Vec3 origin =
        transform_.origin + basis.x * h_offset_ + basis.y * v_offset_;
    return Transform{basis, origin};
}

Mat4 Camera::view_matrix() const noexcept {
    return to_mat4(inverse_orthonormal(camera_transform()));
}

Projection Camera::projection(float aspect) const noexcept {
    const bool keep_width = keep_aspect_ == KeepAspect::Width;
    if (mode_ == ProjectionMode::Orthographic) {
        const float size = keep_width ? size_ / aspect : size_;
        return Projection::orthographic(size, aspect, clip_);
    }
    const float fov_y =
        keep_width ? fov_y_from_fov_x(fov_degrees_, aspect) : fov_degrees_;
    return Projection::perspective(fov_y, aspect, clip_);
}

Vec3 Camera::project_local_ray_normal(Vec2 ndc, float aspect) const noexcept {
    if (mode_ == ProjectionMode::Orthographic) {
        return Vec3{0.0F, 0.0F, -1.0F};
    }
    const Vec2 half_extents = projection(aspect).viewport_half_extents();
    return normalize(
        Vec3{ndc.x * half_extents.x, ndc.y * half_extents.y, -clip_.z_near});
}

Vec3 Camera::project_ray_normal(Vec2 ndc, float aspect) const noexcept {
    return camera_transform().basis * project_local_ray_normal(ndc, aspect);
}

Vec3 Camera::project_ray_origin(Vec2 ndc, float aspect) const noexcept {
    const Transform transform = camera_transform();
    if (mode_ == ProjectionMode::Perspective) {
        return transform.origin;
    }
    const Vec2 half_extents = projection(aspect).viewport_half_extents();
    return transform_point(
        transform,
        Vec3{ndc.x * half_extents.x, ndc.y * half_extents.y, -clip_.z_near});
}

std::optional<Vec2> Camera::unproject_position(Vec3 world,
                                               float aspect) const noexcept {
    const Vec3 local =
        transform_point(inverse_orthonormal(camera_transform()), world);
    const Projection clip = projection(aspect);
    const auto& m = clip.matrix().m;
    const float x = m[0] * local.x + m[4] * local.y + m[8] * local.z + m[12];
    const float y = m[1] * local.x + m[5] * local.y + m[9] * local.z + m[13];
    const float w = m[3] * local.x + m[7] * local.y + m[11] * local.z + m[15];
    if (std::fabs(w) < unproject_epsilon) {
        return std::nullopt;
    }
    return Vec2{x / w, y / w};
}

Vec3 Camera::project_position(Vec2 ndc, float aspect,
                              float z_depth) const noexcept {
    const Vec2 half_extents = projection(aspect).viewport_half_extents();
    const float depth_scale = z_depth / projection(aspect).z_near();
    Vec3 local{ndc.x * half_extents.x, ndc.y * half_extents.y, -z_depth};
    if (mode_ == ProjectionMode::Perspective) {
        local.x *= depth_scale;
        local.y *= depth_scale;
    }
    return transform_point(camera_transform(), local);
}

bool Camera::is_position_behind(Vec3 world) const noexcept {
    const Transform transform = camera_transform();
    return dot(-transform.basis.z, world - transform.origin) < clip_.z_near;
}

} // namespace voxel
