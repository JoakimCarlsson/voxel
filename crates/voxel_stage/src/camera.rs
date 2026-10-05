//! The camera component.

use voxel_math::projection::ClipRange;
use voxel_math::{Transform, Vec3};
use voxel_scene::{CameraSource, clamp_clip, clamp_fov, clamp_size, looking_at};

/// A camera as the stage holds it, with the limits of its setters applied.
#[derive(Clone, Copy, Debug)]
pub struct Camera {
    /// The global transform.
    pub transform: Transform,
    /// Whether the projection is orthographic.
    pub orthographic: bool,
    /// Vertical field of view in degrees.
    fov_degrees: f32,
    /// Height of an orthographic view volume.
    size: f32,
    /// Near and far planes.
    clip: ClipRange,
    /// Whether the width is kept when the aspect changes.
    pub keep_width: bool,
    /// Offset of the frustum along the right axis.
    pub h_offset: f32,
    /// Offset of the frustum along the up axis.
    pub v_offset: f32,
}

impl Default for Camera {
    /// A perspective camera of 75 degrees with clip planes at 0.05 and 4000.
    fn default() -> Self {
        Self {
            transform: Transform::IDENTITY,
            orthographic: false,
            fov_degrees: 75.0,
            size: 1.0,
            clip: ClipRange {
                z_near: 0.05,
                z_far: 4000.0,
            },
            keep_width: false,
            h_offset: 0.0,
            v_offset: 0.0,
        }
    }
}

impl Camera {
    /// Makes the projection perspective.
    pub fn set_perspective(&mut self, fov_y_degrees: f32, clip: ClipRange) {
        self.orthographic = false;
        self.set_fov_degrees(fov_y_degrees);
        self.set_clip_range(clip);
    }

    /// Makes the projection orthographic.
    pub fn set_orthographic(&mut self, size: f32, clip: ClipRange) {
        self.orthographic = true;
        self.set_size(size);
        self.set_clip_range(clip);
    }

    /// Sets the vertical field of view, clamped.
    pub fn set_fov_degrees(&mut self, degrees: f32) {
        self.fov_degrees = clamp_fov(degrees);
    }

    /// The vertical field of view in degrees.
    pub const fn fov_degrees(&self) -> f32 {
        self.fov_degrees
    }

    /// Sets the orthographic size, raised to the least allowed.
    pub fn set_size(&mut self, size: f32) {
        self.size = clamp_size(size);
    }

    /// The orthographic size.
    pub const fn size(&self) -> f32 {
        self.size
    }

    /// Sets the clip planes, raised to the least allowed.
    pub fn set_clip_range(&mut self, clip: ClipRange) {
        self.clip = clamp_clip(clip);
    }

    /// The clip planes.
    pub const fn clip_range(&self) -> ClipRange {
        self.clip
    }

    /// Faces a target from the current position.
    pub fn look_at(&mut self, target: Vec3, up: Vec3) {
        self.transform = looking_at(self.transform.origin, target, up);
    }

    /// Moves to a position and faces a target.
    pub fn look_at_from(&mut self, position: Vec3, target: Vec3, up: Vec3) {
        self.transform = looking_at(position, target, up);
    }

    /// The camera as the frame assembly and the ray queries read it.
    pub const fn source(&self) -> CameraSource {
        CameraSource {
            transform: self.transform,
            orthographic: self.orthographic,
            fov_degrees: self.fov_degrees,
            size: self.size,
            clip: self.clip,
            keep_width: self.keep_width,
            h_offset: self.h_offset,
            v_offset: self.v_offset,
        }
    }
}
