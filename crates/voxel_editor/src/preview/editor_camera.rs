//! The orbit, look, pan, zoom and fly camera of the authoring viewport.

use voxel_math::{Aabb, Transform, Vec3, clamp, max};
use voxel_scene::looking_at;

/// Radians of rotation per pixel of pointer motion.
const ROTATE_RADIANS_PER_PIXEL: f32 = 0.25 * (std::f32::consts::PI / 180.0);
/// The distance at which panning moves at the reference rate.
const PAN_REFERENCE_DISTANCE: f32 = 4.0;
/// Pixels of pointer motion per meter at the reference distance.
const PAN_PIXELS_PER_METER: f32 = 150.0;
/// Pixels of drag per step of drag zoom.
const ZOOM_PIXELS_PER_STEP: f32 = 80.0;
/// The distance factor of one wheel notch.
const ZOOM_PER_NOTCH: f32 = 1.08;
/// The least distance from eye to target.
const MIN_DISTANCE: f32 = 0.05;
/// The greatest distance from eye to target.
const MAX_DISTANCE: f32 = 2000.0;
/// The greatest pitch magnitude in radians.
const PITCH_LIMIT: f32 = 1.55;
/// The fly speed after a reset.
const BASE_FLY_SPEED: f32 = 5.0;
/// The least fly speed.
const MIN_FLY_SPEED: f32 = 0.01;
/// The greatest fly speed.
const MAX_FLY_SPEED: f32 = 1000.0;
/// How far beyond a framed box's radius the camera backs off.
const FRAME_MARGIN: f32 = 1.9;
/// The least radius a framed box counts for.
const MIN_FRAME_DISTANCE: f32 = 0.5;
/// The default target.
const DEFAULT_TARGET: Vec3 = Vec3::new(0.0, 0.75, 0.0);
/// The default distance.
const DEFAULT_DISTANCE: f32 = 6.0;
/// The default yaw in radians.
const DEFAULT_YAW: f32 = 35.0 * (std::f32::consts::PI / 180.0);
/// The default pitch in radians.
const DEFAULT_PITCH: f32 = 25.0 * (std::f32::consts::PI / 180.0);

/// One frame of viewport input driving the editor camera.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CameraInput {
    /// Pointer motion in pixels.
    pub pointer_delta: [f32; 2],
    /// Wheel motion in notches.
    pub wheel: f32,
    /// Orbit about the target.
    pub orbit: bool,
    /// Look about the eye.
    pub look: bool,
    /// Pan the target in the view plane.
    pub pan: bool,
    /// Zoom by dragging.
    pub zoom_drag: bool,
    /// Fly mode: the wheel changes speed and movement applies.
    pub fly: bool,
    /// Fly movement along right, up and forward.
    pub fly_move: Vec3,
    /// A multiplier on the fly speed.
    pub fly_speed_scale: f32,
    /// The frame time in seconds.
    pub delta_seconds: f32,
}

/// Orbit, look, pan, zoom and fly camera that always looks at a target point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EditorCamera {
    /// The point being looked at.
    target: Vec3,
    /// The distance from eye to target.
    distance: f32,
    /// The yaw in radians.
    yaw: f32,
    /// The pitch in radians.
    pitch: f32,
    /// The vertical field of view in degrees.
    fov_degrees: f32,
    /// The base fly speed in meters per second.
    fly_speed: f32,
}

impl Default for EditorCamera {
    /// The default view.
    fn default() -> Self {
        Self {
            target: DEFAULT_TARGET,
            distance: DEFAULT_DISTANCE,
            yaw: DEFAULT_YAW,
            pitch: DEFAULT_PITCH,
            fov_degrees: 60.0,
            fly_speed: BASE_FLY_SPEED,
        }
    }
}

impl EditorCamera {
    /// The unit vector from the target toward the eye, from yaw and pitch.
    fn offset_direction(&self) -> Vec3 {
        let cos_pitch = self.pitch.cos();
        Vec3::new(
            self.yaw.sin() * cos_pitch,
            self.pitch.sin(),
            self.yaw.cos() * cos_pitch,
        )
    }

    /// Multiplies the distance by a factor, clamped to the allowed range.
    fn scale_distance(&mut self, scale: f32) {
        self.distance = clamp(self.distance * scale, MIN_DISTANCE, MAX_DISTANCE);
    }

    /// Applies one frame of input: orbit or look rotation, pan, drag zoom,
    /// wheel zoom or fly speed, and fly movement.
    pub fn update(&mut self, input: &CameraInput) {
        if input.orbit || input.look {
            let eye = self.position();
            self.yaw -= input.pointer_delta[0] * ROTATE_RADIANS_PER_PIXEL;
            self.pitch = clamp(
                self.pitch + (input.pointer_delta[1] * ROTATE_RADIANS_PER_PIXEL),
                -PITCH_LIMIT,
                PITCH_LIMIT,
            );
            if input.look {
                self.target += eye - self.position();
            }
        }

        let view = self.transform();
        if input.pan {
            let scale = (self.distance / PAN_REFERENCE_DISTANCE) / PAN_PIXELS_PER_METER;
            self.target = self.target - (view.basis.x * (input.pointer_delta[0] * scale))
                + (view.basis.y * (input.pointer_delta[1] * scale));
        }

        if input.zoom_drag && input.pointer_delta[1] != 0.0 {
            let steps = input.pointer_delta[1] / ZOOM_PIXELS_PER_STEP;
            self.scale_distance(if steps > 0.0 {
                1.0 + steps
            } else {
                1.0 / (1.0 - steps)
            });
        }

        if input.wheel != 0.0 {
            let scale = ZOOM_PER_NOTCH.powf(input.wheel);
            if input.fly {
                self.fly_speed = clamp(self.fly_speed * scale, MIN_FLY_SPEED, MAX_FLY_SPEED);
            } else {
                self.scale_distance(1.0 / scale);
            }
        }

        if input.fly {
            let speed = self.fly_speed * input.fly_speed_scale * input.delta_seconds;
            let movement = (view.basis.x * input.fly_move.x)
                + (view.basis.y * input.fly_move.y)
                + (-view.basis.z * input.fly_move.z);
            self.target += movement * speed;
        }
    }

    /// Centres the camera on bounds and backs off to fit them.
    pub fn frame(&mut self, bounds: &Aabb) {
        let extent = bounds.max - bounds.min;
        self.target = bounds.center();
        let radius = max(extent.length() * 0.5, MIN_FRAME_DISTANCE);
        self.distance = clamp(radius * FRAME_MARGIN, MIN_DISTANCE, MAX_DISTANCE);
    }

    /// Restores the default view and fly speed.
    pub fn reset(&mut self) {
        self.target = DEFAULT_TARGET;
        self.distance = DEFAULT_DISTANCE;
        self.yaw = DEFAULT_YAW;
        self.pitch = DEFAULT_PITCH;
        self.fly_speed = BASE_FLY_SPEED;
    }

    /// The camera pose looking from its position at the target.
    pub fn transform(&self) -> Transform {
        looking_at(self.position(), self.target, Vec3::new(0.0, 1.0, 0.0))
    }

    /// The eye position.
    pub fn position(&self) -> Vec3 {
        self.target + (self.offset_direction() * self.distance)
    }

    /// The point being looked at.
    pub fn target(&self) -> Vec3 {
        self.target
    }

    /// The distance from eye to target.
    pub fn distance(&self) -> f32 {
        self.distance
    }

    /// The base fly speed in meters per second.
    pub fn fly_speed(&self) -> f32 {
        self.fly_speed
    }

    /// The vertical field of view in degrees.
    pub fn fov_degrees(&self) -> f32 {
        self.fov_degrees
    }

    /// Sets the field of view, clamped to 20 through 110 degrees.
    pub fn set_fov_degrees(&mut self, degrees: f32) {
        self.fov_degrees = clamp(degrees, 20.0, 110.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tells whether two floats agree within a tolerance.
    fn near(a: f32, b: f32, tolerance: f32) -> bool {
        (a - b).abs() < tolerance
    }

    /// Tells whether two vectors agree within a tolerance.
    fn near_vec(a: Vec3, b: Vec3, tolerance: f32) -> bool {
        (a - b).length() < tolerance
    }

    #[test]
    fn camera_zooms_orbits_looks_pans_and_flies() {
        let mut camera = EditorCamera::default();
        let start_distance = camera.distance();
        assert!(start_distance > 0.0);
        assert!(near(
            (camera.position() - camera.target()).length(),
            start_distance,
            1e-4
        ));

        camera.update(&CameraInput {
            wheel: 1.0,
            ..CameraInput::default()
        });
        assert!(camera.distance() < start_distance);
        camera.update(&CameraInput {
            wheel: -1.0,
            ..CameraInput::default()
        });
        assert!(near(camera.distance(), start_distance, 1e-3));

        camera.update(&CameraInput {
            orbit: true,
            pointer_delta: [0.0, 100_000.0],
            ..CameraInput::default()
        });
        assert!(near(
            (camera.position() - camera.target()).length(),
            camera.distance(),
            1e-3
        ));
        assert!(camera.position().y.is_finite());

        let eye_before = camera.position();
        let target_before = camera.target();
        camera.update(&CameraInput {
            look: true,
            pointer_delta: [40.0, 15.0],
            ..CameraInput::default()
        });
        assert!(near_vec(camera.position(), eye_before, 1e-3));
        assert!(!near_vec(camera.target(), target_before, 1e-4));

        let before_zoom_drag = camera.distance();
        camera.update(&CameraInput {
            zoom_drag: true,
            pointer_delta: [0.0, 80.0],
            ..CameraInput::default()
        });
        assert!(camera.distance() > before_zoom_drag);

        let distance_before_fly = camera.distance();
        let speed_before_fly = camera.fly_speed();
        camera.update(&CameraInput {
            fly: true,
            wheel: 1.0,
            ..CameraInput::default()
        });
        assert!(near(camera.distance(), distance_before_fly, 1e-4));
        assert!(camera.fly_speed() > speed_before_fly);

        let before_pan = camera.target();
        camera.update(&CameraInput {
            pan: true,
            pointer_delta: [50.0, 0.0],
            ..CameraInput::default()
        });
        assert!(!near_vec(camera.target(), before_pan, 1e-4));
    }

    #[test]
    fn camera_resets_frames_and_clamps_fov() {
        let mut camera = EditorCamera::default();
        let start_distance = camera.distance();
        camera.update(&CameraInput {
            wheel: 3.0,
            ..CameraInput::default()
        });
        camera.reset();
        assert!(near(camera.distance(), start_distance, 1e-4));

        camera.frame(&Aabb::new(
            Vec3::new(-1.0, -1.0, -1.0),
            Vec3::new(1.0, 1.0, 1.0),
        ));
        assert!(near_vec(camera.target(), Vec3::ZERO, 1e-4));
        assert!(camera.distance() > 1.0);

        let point = Vec3::new(5.0, 5.0, 5.0);
        camera.frame(&Aabb::new(point, point));
        assert!(near_vec(camera.target(), point, 1e-4));
        assert!(camera.distance() > 0.0);

        camera.set_fov_degrees(1000.0);
        assert!(camera.fov_degrees() <= 110.0);
        camera.set_fov_degrees(0.0);
        assert!(camera.fov_degrees() >= 20.0);
    }
}
