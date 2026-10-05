//! The scene's camera, light and world volume calls: the limits their setters
//! apply and the geometry of a camera, as plain functions of the values the
//! caller keeps. Every pointer argument is to memory the caller owns, read or
//! written during the call and never kept.

#![allow(
    unsafe_code,
    reason = "this module is where the caller's raw pointers become references"
)]

use voxel_math::projection::ClipRange;
use voxel_math::{Basis, Transform, Vec3};
use voxel_scene::{
    CameraSource, Limit, clamp_clip, clamp_fov, clamp_light, clamp_size, light_facing, looking_at,
    volume_dims, volume_size,
};

use super::frame_assembly::CameraSourceC;

/// The camera a pointer names.
///
/// # Safety
///
/// `camera` must be valid for reads of one camera.
unsafe fn camera_of(camera: *const CameraSourceC) -> Option<CameraSource> {
    // SAFETY: guaranteed by the caller.
    unsafe { camera.as_ref() }.map(CameraSourceC::source)
}

/// Clamps a vertical field of view in degrees.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_camera_clamp_fov(degrees: f32) -> f32 {
    clamp_fov(degrees)
}

/// Clamps an orthographic size.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_camera_clamp_size(size: f32) -> f32 {
    clamp_size(size)
}

/// Clamps a near and far plane, writing both.
///
/// # Safety
///
/// `clip` must be valid for writes of two floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_camera_clamp_clip(z_near: f32, z_far: f32, clip: *mut f32) {
    let clamped = clamp_clip(ClipRange { z_near, z_far });
    // SAFETY: guaranteed by the caller.
    if let Some(target) = unsafe { clip.cast::<[f32; 2]>().as_mut() } {
        *target = [clamped.z_near, clamped.z_far];
    }
}

/// Writes the transform that faces a target from an eye.
///
/// # Safety
///
/// `transform` must be valid for a write of one transform.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_looking_at(
    eye: Vec3,
    target: Vec3,
    up: Vec3,
    transform: *mut Transform,
) {
    // SAFETY: guaranteed by the caller.
    if let Some(target_transform) = unsafe { transform.as_mut() } {
        *target_transform = looking_at(eye, target, up);
    }
}

/// Writes the pose of a camera's view, the frustum offsets applied.
///
/// # Safety
///
/// `camera` and `transform` must be valid for a read and a write.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_camera_transform(
    camera: *const CameraSourceC,
    transform: *mut Transform,
) {
    // SAFETY: guaranteed by the caller.
    let (Some(source), Some(target)) =
        (unsafe { camera_of(camera) }, unsafe { transform.as_mut() })
    else {
        return;
    };
    *target = source.camera_transform();
}

/// Writes the world to view matrix of a camera.
///
/// # Safety
///
/// `camera` must be valid for a read and `matrix` for sixteen floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_camera_view(camera: *const CameraSourceC, matrix: *mut f32) {
    // SAFETY: guaranteed by the caller.
    let (Some(source), Some(target)) = (unsafe { camera_of(camera) }, unsafe {
        matrix.cast::<[f32; 16]>().as_mut()
    }) else {
        return;
    };
    *target = source.view_matrix().m;
}

/// Writes the view to clip matrix of a camera.
///
/// # Safety
///
/// `camera` must be valid for a read and `matrix` for sixteen floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_camera_projection(
    camera: *const CameraSourceC,
    aspect: f32,
    matrix: *mut f32,
) {
    // SAFETY: guaranteed by the caller.
    let (Some(source), Some(target)) = (unsafe { camera_of(camera) }, unsafe {
        matrix.cast::<[f32; 16]>().as_mut()
    }) else {
        return;
    };
    *target = source.projection_matrix(aspect).m;
}

/// Writes the direction of a ray through a point of the screen: in the
/// camera's own space when `local` is nonzero, otherwise in the world.
///
/// # Safety
///
/// `camera` and `ndc` must be valid for reads and `direction` for a write.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_camera_ray_normal(
    camera: *const CameraSourceC,
    ndc: *const f32,
    aspect: f32,
    local: u32,
    direction: *mut Vec3,
) {
    // SAFETY: guaranteed by the caller.
    let (Some(source), Some(point), Some(target)) = (
        unsafe { camera_of(camera) },
        unsafe { ndc.cast::<[f32; 2]>().as_ref() },
        unsafe { direction.as_mut() },
    ) else {
        return;
    };
    *target = if local != 0 {
        source.local_ray_normal(*point, aspect)
    } else {
        source.ray_normal(*point, aspect)
    };
}

/// Writes where a ray through a point of the screen starts.
///
/// # Safety
///
/// `camera` and `ndc` must be valid for reads and `origin` for a write.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_camera_ray_origin(
    camera: *const CameraSourceC,
    ndc: *const f32,
    aspect: f32,
    origin: *mut Vec3,
) {
    // SAFETY: guaranteed by the caller.
    let (Some(source), Some(point), Some(target)) = (
        unsafe { camera_of(camera) },
        unsafe { ndc.cast::<[f32; 2]>().as_ref() },
        unsafe { origin.as_mut() },
    ) else {
        return;
    };
    *target = source.ray_origin(*point, aspect);
}

/// Writes where a point of the world falls on the screen; returns zero when it
/// has no position there.
///
/// # Safety
///
/// `camera` must be valid for a read and `screen` for two floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_camera_unproject(
    camera: *const CameraSourceC,
    world: Vec3,
    aspect: f32,
    screen: *mut f32,
) -> u32 {
    // SAFETY: guaranteed by the caller.
    let (Some(source), Some(target)) = (unsafe { camera_of(camera) }, unsafe {
        screen.cast::<[f32; 2]>().as_mut()
    }) else {
        return 0;
    };
    match source.unproject(world, aspect) {
        Some(found) => {
            *target = found;
            1
        }
        None => 0,
    }
}

/// Writes the world position of a point of the screen at a depth.
///
/// # Safety
///
/// `camera` and `ndc` must be valid for reads and `position` for a write.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_camera_project_position(
    camera: *const CameraSourceC,
    ndc: *const f32,
    aspect: f32,
    z_depth: f32,
    position: *mut Vec3,
) {
    // SAFETY: guaranteed by the caller.
    let (Some(source), Some(point), Some(target)) = (
        unsafe { camera_of(camera) },
        unsafe { ndc.cast::<[f32; 2]>().as_ref() },
        unsafe { position.as_mut() },
    ) else {
        return;
    };
    *target = source.project_position(*point, aspect, z_depth);
}

/// Whether a point of the world is behind the camera's near plane.
///
/// # Safety
///
/// `camera` must be valid for a read.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_camera_is_behind(camera: *const CameraSourceC, world: Vec3) -> u32 {
    // SAFETY: guaranteed by the caller.
    unsafe { camera_of(camera) }.map_or(0, |source| u32::from(source.is_behind(world)))
}

/// Applies the limit of a light setting: 0 energy, 1 angular size, 2 range, 3
/// size, 4 spot angle, 5 spot blend.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_light_clamp(setting: u32, value: f32) -> f32 {
    let limit = match setting {
        0 => Limit::Energy,
        1 => Limit::AngularSize,
        2 => Limit::Range,
        3 => Limit::Size,
        4 => Limit::SpotAngle,
        _ => Limit::SpotBlend,
    };
    clamp_light(limit, value)
}

/// Writes the basis that faces a light along a direction from a position.
///
/// # Safety
///
/// `basis` must be valid for a write of one basis.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_light_facing(origin: Vec3, direction: Vec3, basis: *mut Basis) {
    // SAFETY: guaranteed by the caller.
    if let Some(target) = unsafe { basis.as_mut() } {
        *target = light_facing(origin, direction);
    }
}

/// Writes the dimensions in voxels of a world volume of a size in metres.
///
/// # Safety
///
/// `dims` must be valid for writes of three integers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_volume_dims(size: Vec3, dims: *mut u32) {
    // SAFETY: guaranteed by the caller.
    if let Some(target) = unsafe { dims.cast::<[u32; 3]>().as_mut() } {
        *target = volume_dims(size);
    }
}

/// Writes the size in metres of a world volume of dimensions in voxels.
///
/// # Safety
///
/// `dims` must be valid for reads of three integers and `size` for a write.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_volume_size(dims: *const u32, size: *mut Vec3) {
    // SAFETY: guaranteed by the caller.
    let (Some(read), Some(target)) = (unsafe { dims.cast::<[u32; 3]>().as_ref() }, unsafe {
        size.as_mut()
    }) else {
        return;
    };
    *target = volume_size(*read);
}
