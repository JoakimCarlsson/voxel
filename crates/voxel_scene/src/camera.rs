//! The camera: the limits its setters apply, its pose and projection, and the
//! rays and positions it converts between the screen and the world.

use voxel_math::projection::{self, ClipRange};
use voxel_math::{Basis, Mat4, Transform, Vec3, select_clamp, select_max};
use voxel_render::frame::{Camera, Mat4 as FrameMat4, Vec2};

/// A camera component as the scene holds it, with the limits of its setters
/// already applied.
#[derive(Clone, Copy, Debug)]
pub struct CameraSource {
    /// The camera's global transform.
    pub transform: Transform,
    /// Whether the projection is orthographic.
    pub orthographic: bool,
    /// Vertical field of view in degrees.
    pub fov_degrees: f32,
    /// Height of an orthographic view volume.
    pub size: f32,
    /// Near and far planes.
    pub clip: ClipRange,
    /// Whether the width, not the height, is kept when the aspect changes.
    pub keep_width: bool,
    /// Offset of the frustum along the camera's right axis.
    pub h_offset: f32,
    /// Offset of the frustum along the camera's up axis.
    pub v_offset: f32,
}

/// Converts degrees to radians.
fn radians(degrees: f32) -> f32 {
    degrees * (std::f32::consts::PI / 180.0)
}

/// Converts radians to degrees.
fn degrees(radians: f32) -> f32 {
    radians * (180.0 / std::f32::consts::PI)
}

/// Gram-Schmidt orthonormalizes a basis, keeping its x axis direction and the
/// plane of x and y.
fn orthonormalized(basis: &Basis) -> Basis {
    let x = basis.x.normalize();
    let y = (basis.y - x * basis.y.dot(x)).normalize();
    let z = x.cross(y);
    Basis::new(x, y, z)
}

/// Converts a horizontal field of view to a vertical one.
fn fov_y_from_fov_x(fov_x_degrees: f32, aspect: f32) -> f32 {
    degrees(2.0 * (((radians(fov_x_degrees) * 0.5).tan()) / aspect).atan())
}

/// Converts a matrix of `voxel_math` to the frame's matrix.
const fn frame_matrix(matrix: Mat4) -> FrameMat4 {
    FrameMat4 { m: matrix.m }
}

impl CameraSource {
    /// The pose of the view: the orthonormalized basis, the origin moved by
    /// the frustum offsets.
    pub(crate) fn posed(&self) -> Transform {
        let basis = orthonormalized(&self.transform.basis);
        let origin: Vec3 =
            self.transform.origin + basis.x * self.h_offset + basis.y * self.v_offset;
        Transform::new(basis, origin)
    }

    /// The projection matrix for a target of the given aspect ratio.
    pub(crate) fn projection(&self, aspect: f32) -> Mat4 {
        if self.orthographic {
            let size = if self.keep_width {
                self.size / aspect
            } else {
                self.size
            };
            return projection::orthographic(size, aspect, self.clip);
        }
        let fov_y = if self.keep_width {
            fov_y_from_fov_x(self.fov_degrees, aspect)
        } else {
            self.fov_degrees
        };
        projection::perspective(fov_y, aspect, self.clip)
    }

    /// Captures the camera for a target of the given aspect ratio: its pose,
    /// near plane and depth-corrected view projection.
    pub fn capture(&self, aspect: f32) -> Camera {
        let posed = self.posed();
        let matrix = self.projection(aspect);
        let view = Mat4::from_transform(&posed.inverse_orthonormal());
        let [half_width, half_height] = projection::viewport_half_extents(&matrix);
        let view_projection = projection::vulkan_depth_correction()
            .mul(&matrix)
            .mul(&view);
        Camera {
            position: posed.origin,
            right: posed.basis.x,
            up: posed.basis.y,
            forward: -posed.basis.z,
            near_half_extents: Vec2::new(half_width, half_height),
            z_near: projection::z_near(&matrix),
            view_projection: frame_matrix(view_projection),
            orthographic: self.orthographic,
        }
    }
}

/// The least vertical field of view in degrees.
const MIN_FOV_DEGREES: f32 = 1.0;

/// The greatest vertical field of view in degrees.
const MAX_FOV_DEGREES: f32 = 179.0;

/// The least orthographic size.
const MIN_SIZE: f32 = 0.001;

/// The least near plane distance.
const MIN_Z_NEAR: f32 = 0.001;

/// Below this the divisor of an unprojection counts as zero.
const UNPROJECT_EPSILON: f32 = 1e-6;

/// Clamps a vertical field of view to what a camera accepts.
pub fn clamp_fov(degrees: f32) -> f32 {
    select_clamp(degrees, MIN_FOV_DEGREES, MAX_FOV_DEGREES)
}

/// Raises an orthographic size to what a camera accepts.
pub fn clamp_size(size: f32) -> f32 {
    select_max(size, MIN_SIZE)
}

/// Raises clip distances to what a camera accepts: the near plane at least a
/// millimetre out, the far plane at least a millimetre beyond it.
pub fn clamp_clip(clip: ClipRange) -> ClipRange {
    let z_near = select_max(clip.z_near, MIN_Z_NEAR);
    let z_far = select_max(clip.z_far, z_near + MIN_Z_NEAR);
    ClipRange { z_near, z_far }
}

/// The transform that faces a target from an eye, the up axis kept upward.
pub fn looking_at(eye: Vec3, target: Vec3, up: Vec3) -> Transform {
    let back = (eye - target).normalize();
    let right = up.cross(eye - target).normalize();
    let true_up = back.cross(right);
    Transform::new(Basis::new(right, true_up, back), eye)
}

impl CameraSource {
    /// The pose of the view, public for callers that need the offset frame.
    pub fn camera_transform(&self) -> Transform {
        self.posed()
    }

    /// The world to view matrix.
    pub fn view_matrix(&self) -> Mat4 {
        Mat4::from_transform(&self.posed().inverse_orthonormal())
    }

    /// The view to clip matrix for a target of the given aspect ratio.
    pub fn projection_matrix(&self, aspect: f32) -> Mat4 {
        self.projection(aspect)
    }

    /// The direction of a ray through a point of the screen in the camera's own
    /// space.
    pub fn local_ray_normal(&self, ndc: [f32; 2], aspect: f32) -> Vec3 {
        if self.orthographic {
            return Vec3::new(0.0, 0.0, -1.0);
        }
        let [half_width, half_height] = projection::viewport_half_extents(&self.projection(aspect));
        Vec3::new(ndc[0] * half_width, ndc[1] * half_height, -self.clip.z_near).normalize()
    }

    /// The direction of a ray through a point of the screen in the world.
    pub fn ray_normal(&self, ndc: [f32; 2], aspect: f32) -> Vec3 {
        self.posed().basis * self.local_ray_normal(ndc, aspect)
    }

    /// Where a ray through a point of the screen starts.
    pub fn ray_origin(&self, ndc: [f32; 2], aspect: f32) -> Vec3 {
        let transform = self.posed();
        if !self.orthographic {
            return transform.origin;
        }
        let [half_width, half_height] = projection::viewport_half_extents(&self.projection(aspect));
        transform.transform_point(Vec3::new(
            ndc[0] * half_width,
            ndc[1] * half_height,
            -self.clip.z_near,
        ))
    }

    /// Where a point of the world falls on the screen; none when it is on the
    /// camera's plane.
    pub fn unproject(&self, world: Vec3, aspect: f32) -> Option<[f32; 2]> {
        let local = self.posed().inverse_orthonormal().transform_point(world);
        let m = self.projection(aspect).m;
        let x = m[0] * local.x + m[4] * local.y + m[8] * local.z + m[12];
        let y = m[1] * local.x + m[5] * local.y + m[9] * local.z + m[13];
        let w = m[3] * local.x + m[7] * local.y + m[11] * local.z + m[15];
        if w.abs() < UNPROJECT_EPSILON {
            return None;
        }
        Some([x / w, y / w])
    }

    /// The world position of a point of the screen at a depth.
    pub fn project_position(&self, ndc: [f32; 2], aspect: f32, z_depth: f32) -> Vec3 {
        let matrix = self.projection(aspect);
        let [half_width, half_height] = projection::viewport_half_extents(&matrix);
        let depth_scale = z_depth / projection::z_near(&matrix);
        let mut local = Vec3::new(ndc[0] * half_width, ndc[1] * half_height, -z_depth);
        if !self.orthographic {
            local.x *= depth_scale;
            local.y *= depth_scale;
        }
        self.posed().transform_point(local)
    }

    /// Whether a point of the world is behind the near plane.
    pub fn is_behind(&self, world: Vec3) -> bool {
        let transform = self.posed();
        (-transform.basis.z).dot(world - transform.origin) < self.clip.z_near
    }
}
