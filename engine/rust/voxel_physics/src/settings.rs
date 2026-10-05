//! Simulation settings.

use voxel_math::Vec3;

/// Tunable parameters of the fixed-step simulation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// Acceleration of gravity in metres per second squared.
    pub gravity: Vec3,
    /// Length of one fixed step in seconds.
    pub fixed_step_seconds: f32,
    /// Substeps per step.
    pub substeps: u32,
    /// Most steps a frame runs.
    pub max_steps_per_frame: u32,
    /// Contact spring frequency.
    pub contact_hertz: f32,
    /// Contact spring damping ratio.
    pub contact_damping_ratio: f32,
    /// Largest speed at which penetration is resolved.
    pub contact_push_out_speed: f32,
    /// Approach speed below which restitution is ignored.
    pub restitution_threshold: f32,
    /// Allowed penetration in metres.
    pub linear_slop: f32,
    /// Linear speed below which a body may sleep.
    pub sleep_velocity_threshold: f32,
    /// Angular speed below which a body may sleep.
    pub sleep_angular_velocity_threshold: f32,
    /// Seconds below the thresholds before an island sleeps.
    pub time_to_sleep: f32,
    /// Whether islands may sleep.
    pub sleeping_enabled: bool,
    /// Whether contacts are reused while bodies barely move.
    pub contact_recycling_enabled: bool,
    /// Whether fast bodies are swept against static shapes.
    pub continuous_enabled: bool,
    /// Worker threads; zero picks automatically.
    pub worker_threads: u32,
    /// Preferred solver lane count; zero picks automatically, which is eight
    /// with AVX2 and four otherwise. Four and eight are honoured, eight only
    /// with AVX2. One selects the scalar kernels, which the C++ does not have.
    pub simd_lanes: u32,
}

impl Default for Settings {
    /// Returns the C++ defaults: standard gravity, 60 Hz steps, four
    /// substeps, 5 mm slop and half a second to sleep.
    fn default() -> Self {
        Self {
            gravity: Vec3::new(0.0, -9.81, 0.0),
            fixed_step_seconds: 1.0 / 60.0,
            substeps: 4,
            max_steps_per_frame: 4,
            contact_hertz: 30.0,
            contact_damping_ratio: 10.0,
            contact_push_out_speed: 3.0,
            restitution_threshold: 1.0,
            linear_slop: 0.005,
            sleep_velocity_threshold: 0.05,
            sleep_angular_velocity_threshold: 0.05,
            time_to_sleep: 0.5,
            sleeping_enabled: true,
            contact_recycling_enabled: true,
            continuous_enabled: true,
            worker_threads: 0,
            simd_lanes: 0,
        }
    }
}
