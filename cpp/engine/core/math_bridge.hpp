#pragma once

#include <cstdint>

/**
 * The boundary to the Rust math crate: matrices and projections. Matrices are
 * 16 floats in column-major order and points are 3 floats. The calls mirror
 * `engine/rust/voxel_native/src/ffi/math.rs`.
 */
extern "C" {

/** @brief Multiplies two matrices. */
void voxel_mat4_multiply(const float* a, const float* b, float* out);
/** @brief Inverts a matrix, giving the identity when it is singular. */
void voxel_mat4_inverse(const float* matrix, float* out);
/** @brief Transforms a point and divides by w. */
void voxel_mat4_transform_point(const float* matrix, const float* point,
                                float* out);
/** @brief Builds a perspective projection. */
void voxel_projection_perspective(float fov_y_degrees, float aspect,
                                  float z_near, float z_far, float* out);
/** @brief Builds an orthographic projection. */
void voxel_projection_orthographic(float size, float aspect, float z_near,
                                   float z_far, float* out);
/** @brief Writes the matrix that converts an OpenGL-style clip space projection
 * to Vulkan's. */
void voxel_projection_vulkan_depth_correction(float* out);
/** @brief Reports whether a projection has no perspective divide. */
std::uint32_t voxel_projection_is_orthographic(const float* matrix);
/** @brief Returns a projection's near plane distance. */
float voxel_projection_z_near(const float* matrix);
/** @brief Returns a projection's far plane distance. */
float voxel_projection_z_far(const float* matrix);
/** @brief Returns a projection's width divided by height. */
float voxel_projection_aspect(const float* matrix);
/** @brief Returns a projection's vertical field of view in degrees. */
float voxel_projection_fov_y_degrees(const float* matrix);
/** @brief Writes half the width and height of the view volume at the near
 * plane. */
void voxel_projection_half_extents(const float* matrix, float* out);

} // extern "C"
