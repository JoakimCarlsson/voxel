//! Projection matrices and the queries recovered from their entries.

use crate::mat4::Mat4;
use crate::vec3::Vec3;

/// Near and far clip distances in meters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClipRange {
    /// The near plane distance.
    pub z_near: f32,
    /// The far plane distance.
    pub z_far: f32,
}

/// Converts degrees to radians.
fn radians(degrees: f32) -> f32 {
    degrees * (std::f32::consts::PI / 180.0)
}

/// Converts radians to degrees.
fn degrees(radians: f32) -> f32 {
    radians * (180.0 / std::f32::consts::PI)
}

/// A perspective projection matrix.
pub fn perspective(fov_y_degrees: f32, aspect: f32, clip: ClipRange) -> Mat4 {
    let tan_half_fov = (radians(fov_y_degrees) * 0.5).tan();
    let depth = clip.z_far - clip.z_near;
    let mut matrix = Mat4::ZERO;
    matrix.m[0] = 1.0 / ((radians(fov_y_degrees) * 0.5).tan() * aspect);
    matrix.m[5] = 1.0 / tan_half_fov;
    matrix.m[10] = -(clip.z_far + clip.z_near) / depth;
    matrix.m[11] = -1.0;
    matrix.m[14] = -2.0 * clip.z_far * clip.z_near / depth;
    matrix
}

/// An orthographic projection matrix whose view volume is `size` tall.
pub fn orthographic(size: f32, aspect: f32, clip: ClipRange) -> Mat4 {
    let half_height = size * 0.5;
    let half_width = size * aspect * 0.5;
    let depth = clip.z_far - clip.z_near;
    let mut matrix = Mat4::ZERO;
    matrix.m[0] = 1.0 / half_width;
    matrix.m[5] = 1.0 / half_height;
    matrix.m[10] = -2.0 / depth;
    matrix.m[14] = -(clip.z_far + clip.z_near) / depth;
    matrix.m[15] = 1.0;
    matrix
}

/// The matrix that converts an OpenGL-style clip space projection to Vulkan's:
/// it flips Y and remaps depth from [-1, 1] to [0, 1].
pub fn vulkan_depth_correction() -> Mat4 {
    let mut correction = Mat4::IDENTITY;
    correction.m[5] = -1.0;
    correction.m[10] = -0.5;
    correction.m[14] = 0.5;
    correction
}

/// Whether the projection has no perspective divide.
pub fn is_orthographic(matrix: &Mat4) -> bool {
    matrix.m[11] == 0.0
}

/// The near plane distance.
pub fn z_near(matrix: &Mat4) -> f32 {
    if is_orthographic(matrix) {
        (matrix.m[14] + 1.0) / matrix.m[10]
    } else {
        matrix.m[14] / (matrix.m[10] - 1.0)
    }
}

/// The far plane distance.
pub fn z_far(matrix: &Mat4) -> f32 {
    if is_orthographic(matrix) {
        (matrix.m[14] - 1.0) / matrix.m[10]
    } else {
        matrix.m[14] / (matrix.m[10] + 1.0)
    }
}

/// Width divided by height.
pub fn aspect(matrix: &Mat4) -> f32 {
    matrix.m[5] / matrix.m[0]
}

/// The vertical field of view in degrees, 0 when orthographic.
pub fn fov_y_degrees(matrix: &Mat4) -> f32 {
    if is_orthographic(matrix) {
        0.0
    } else {
        degrees(2.0 * (1.0 / matrix.m[5]).atan())
    }
}

/// Half the width and height of the view volume at the near plane.
pub fn viewport_half_extents(matrix: &Mat4) -> [f32; 2] {
    if is_orthographic(matrix) {
        return [1.0 / matrix.m[0], 1.0 / matrix.m[5]];
    }
    let near = z_near(matrix);
    [near / matrix.m[0], near / matrix.m[5]]
}

/// Transforms a view-space point to clip space with the perspective divide
/// applied.
pub fn xform(matrix: &Mat4, view_point: Vec3) -> Vec3 {
    matrix.transform_point(view_point)
}
