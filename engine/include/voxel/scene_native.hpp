#pragma once

#include <cstdint>
#include <voxel/math.hpp>

/*
 * The scene geometry that lives in Rust: the limits the setters of cameras,
 * lights and the world volume apply, and the geometry of a camera. The
 * functions take the values the C++ classes keep and keep nothing. The
 * structs mirror those in `engine/rust/voxel_native/src/ffi/`; this header is
 * the declaration of that boundary for the inline members of the public
 * classes and is not an interface for games.
 */

namespace voxel::detail {

/** The settings of a camera as the Rust geometry reads them. */
struct CameraParams {
    Transform transform;
    std::uint32_t orthographic;
    float fov_degrees;
    float size;
    float z_near;
    float z_far;
    std::uint32_t keep_width;
    float h_offset;
    float v_offset;
};

static_assert(sizeof(CameraParams) == 80);

} // namespace voxel::detail

extern "C" {

/** @brief Clamps a vertical field of view in degrees. */
float voxel_camera_clamp_fov(float degrees);
/** @brief Clamps an orthographic size. */
float voxel_camera_clamp_size(float size);
/** @brief Clamps a near and far plane, writing both. */
void voxel_camera_clamp_clip(float z_near, float z_far, float* clip);
/** @brief Writes the transform that faces a target from an eye. */
void voxel_looking_at(voxel::Vec3 eye, voxel::Vec3 target, voxel::Vec3 up,
                      voxel::Transform* transform);
/** @brief Writes the pose of a camera's view, the frustum offsets applied. */
void voxel_camera_transform(const voxel::detail::CameraParams* camera,
                            voxel::Transform* transform);
/** @brief Writes the world to view matrix of a camera. */
void voxel_camera_view(const voxel::detail::CameraParams* camera,
                       float* matrix);
/** @brief Writes the view to clip matrix of a camera. */
void voxel_camera_projection(const voxel::detail::CameraParams* camera,
                             float aspect, float* matrix);
/** @brief Writes the direction of a ray through a point of the screen. */
void voxel_camera_ray_normal(const voxel::detail::CameraParams* camera,
                             const float* ndc, float aspect,
                             std::uint32_t local, voxel::Vec3* direction);
/** @brief Writes where a ray through a point of the screen starts. */
void voxel_camera_ray_origin(const voxel::detail::CameraParams* camera,
                             const float* ndc, float aspect,
                             voxel::Vec3* origin);
/** @brief Writes where a world point falls on the screen; zero when none. */
std::uint32_t voxel_camera_unproject(const voxel::detail::CameraParams* camera,
                                     voxel::Vec3 world, float aspect,
                                     float* screen);
/** @brief Writes the world position of a point of the screen at a depth. */
void voxel_camera_project_position(const voxel::detail::CameraParams* camera,
                                   const float* ndc, float aspect,
                                   float z_depth, voxel::Vec3* position);
/** @brief Whether a world point is behind the near plane. */
std::uint32_t voxel_camera_is_behind(const voxel::detail::CameraParams* camera,
                                     voxel::Vec3 world);
/** @brief Applies the limit of a light setting: 0 energy, 1 angular size, 2
 * range, 3 size, 4 spot angle, 5 spot blend. */
float voxel_light_clamp(std::uint32_t setting, float value);
/** @brief Writes the basis that faces a light along a direction. */
void voxel_light_facing(voxel::Vec3 origin, voxel::Vec3 direction,
                        voxel::Basis* basis);
/** @brief Writes the dimensions of a world volume of a size in metres. */
void voxel_volume_dims(voxel::Vec3 size, std::uint32_t* dims);
/** @brief Writes the size in metres of a world volume of dimensions. */
void voxel_volume_size(const std::uint32_t* dims, voxel::Vec3* size);

} // extern "C"
