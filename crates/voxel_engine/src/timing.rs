//! The timing a frame and a fixed physics step hand to the application and to
//! behaviours.

/// Timing and view information for a rendered frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameInfo {
    /// Seconds since the first frame.
    pub elapsed_seconds: f64,
    /// Seconds the frame advances by.
    pub delta_seconds: f32,
    /// Frames before this one.
    pub frame_index: u64,
    /// Fixed steps this frame ran.
    pub physics_steps: u32,
    /// How far between the last fixed step and the next the frame is.
    pub physics_alpha: f32,
    /// Width over height of the render resolution.
    pub aspect_ratio: f32,
}

impl Default for FrameInfo {
    /// A frame at time zero with no steps, a full alpha and a square view.
    fn default() -> Self {
        Self {
            elapsed_seconds: 0.0,
            delta_seconds: 0.0,
            frame_index: 0,
            physics_steps: 0,
            physics_alpha: 1.0,
            aspect_ratio: 1.0,
        }
    }
}

/// Timing information for a fixed physics step.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FixedFrameInfo {
    /// Seconds since the first frame.
    pub elapsed_seconds: f64,
    /// The length of the step in seconds.
    pub step_seconds: f32,
    /// Steps the physics world has taken before this one.
    pub step_index: u64,
}
