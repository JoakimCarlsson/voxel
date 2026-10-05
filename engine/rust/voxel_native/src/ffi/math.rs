//! The matrix and projection calls. Matrices are 16 floats in column-major
//! order and points are 3 floats; every pointer is to memory the caller owns.

#![allow(
    unsafe_code,
    reason = "this module is where the caller's raw pointers become references"
)]

use voxel_math::projection::{self, ClipRange};
use voxel_math::{Mat4, Vec3};

/// Reads a matrix.
///
/// # Safety
///
/// `matrix` must be readable for 16 floats.
unsafe fn read(matrix: *const f32) -> Mat4 {
    let mut m = [0.0_f32; 16];
    // SAFETY: the caller guarantees `matrix` is readable for 16 floats.
    unsafe { matrix.copy_to_nonoverlapping(m.as_mut_ptr(), 16) };
    Mat4 { m }
}

/// Writes a matrix.
///
/// # Safety
///
/// `out` must be writable for 16 floats.
unsafe fn write(out: *mut f32, matrix: &Mat4) {
    // SAFETY: the caller guarantees `out` is writable for 16 floats.
    unsafe { out.copy_from_nonoverlapping(matrix.m.as_ptr(), 16) };
}

/// Multiplies two matrices.
///
/// # Safety
///
/// `a` and `b` must be readable for 16 floats and `out` writable for 16.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_mat4_multiply(a: *const f32, b: *const f32, out: *mut f32) {
    // SAFETY: the caller guarantees the pointers are valid for 16 floats.
    unsafe { write(out, &read(a).mul(&read(b))) };
}

/// Inverts a matrix, giving the identity when it is singular.
///
/// # Safety
///
/// `matrix` must be readable for 16 floats and `out` writable for 16.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_mat4_inverse(matrix: *const f32, out: *mut f32) {
    // SAFETY: the caller guarantees the pointers are valid for 16 floats.
    unsafe { write(out, &read(matrix).inverse()) };
}

/// Transforms a point and divides by w.
///
/// # Safety
///
/// `matrix` must be readable for 16 floats, `point` for 3 and `out` writable
/// for 3.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_mat4_transform_point(
    matrix: *const f32,
    point: *const f32,
    out: *mut f32,
) {
    // SAFETY: the caller guarantees the pointers are valid for their counts.
    unsafe {
        let mut input = [0.0_f32; 3];
        point.copy_to_nonoverlapping(input.as_mut_ptr(), 3);
        let result = read(matrix).transform_point(Vec3::from_array(input));
        out.copy_from_nonoverlapping(result.to_array().as_ptr(), 3);
    }
}

/// Builds a perspective projection.
///
/// # Safety
///
/// `out` must be writable for 16 floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_projection_perspective(
    fov_y_degrees: f32,
    aspect: f32,
    z_near: f32,
    z_far: f32,
    out: *mut f32,
) {
    let matrix = projection::perspective(fov_y_degrees, aspect, ClipRange { z_near, z_far });
    // SAFETY: the caller guarantees `out` is writable for 16 floats.
    unsafe { write(out, &matrix) };
}

/// Builds an orthographic projection.
///
/// # Safety
///
/// `out` must be writable for 16 floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_projection_orthographic(
    size: f32,
    aspect: f32,
    z_near: f32,
    z_far: f32,
    out: *mut f32,
) {
    let matrix = projection::orthographic(size, aspect, ClipRange { z_near, z_far });
    // SAFETY: the caller guarantees `out` is writable for 16 floats.
    unsafe { write(out, &matrix) };
}

/// Whether a projection has no perspective divide.
///
/// # Safety
///
/// `matrix` must be readable for 16 floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_projection_is_orthographic(matrix: *const f32) -> u32 {
    // SAFETY: the caller guarantees `matrix` is readable for 16 floats.
    u32::from(projection::is_orthographic(&unsafe { read(matrix) }))
}

/// A projection's near plane distance.
///
/// # Safety
///
/// `matrix` must be readable for 16 floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_projection_z_near(matrix: *const f32) -> f32 {
    // SAFETY: the caller guarantees `matrix` is readable for 16 floats.
    projection::z_near(&unsafe { read(matrix) })
}

/// A projection's far plane distance.
///
/// # Safety
///
/// `matrix` must be readable for 16 floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_projection_z_far(matrix: *const f32) -> f32 {
    // SAFETY: the caller guarantees `matrix` is readable for 16 floats.
    projection::z_far(&unsafe { read(matrix) })
}

/// A projection's width divided by height.
///
/// # Safety
///
/// `matrix` must be readable for 16 floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_projection_aspect(matrix: *const f32) -> f32 {
    // SAFETY: the caller guarantees `matrix` is readable for 16 floats.
    projection::aspect(&unsafe { read(matrix) })
}

/// A projection's vertical field of view in degrees.
///
/// # Safety
///
/// `matrix` must be readable for 16 floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_projection_fov_y_degrees(matrix: *const f32) -> f32 {
    // SAFETY: the caller guarantees `matrix` is readable for 16 floats.
    projection::fov_y_degrees(&unsafe { read(matrix) })
}

/// Half the width and height of a projection's view volume at the near plane.
///
/// # Safety
///
/// `matrix` must be readable for 16 floats and `out` writable for 2.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_projection_half_extents(matrix: *const f32, out: *mut f32) {
    // SAFETY: the caller guarantees the pointers are valid for their counts.
    unsafe {
        let extents = projection::viewport_half_extents(&read(matrix));
        out.copy_from_nonoverlapping(extents.as_ptr(), 2);
    }
}

/// Writes the matrix that converts an OpenGL-style clip space projection to
/// Vulkan's.
///
/// # Safety
///
/// `out` must be writable for 16 floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_projection_vulkan_depth_correction(out: *mut f32) {
    // SAFETY: the caller guarantees `out` is writable for 16 floats.
    unsafe { write(out, &projection::vulkan_depth_correction()) };
}
