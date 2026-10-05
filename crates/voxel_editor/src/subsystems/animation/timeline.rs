//! Time and screen mapping, snapping and playhead advance of the timeline.

use voxel_animation::{Clip, LoopMode};
use voxel_math::{clamp, max};

/// Maps seconds to screen x for the visible span of the timeline.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TimelineLane {
    /// The left edge of the lane in pixels.
    pub left: f32,
    /// The right edge of the lane in pixels.
    pub right: f32,
    /// The time at the left edge.
    pub seconds_at_left: f32,
    /// The scale of the lane.
    pub pixels_per_second: f32,
}

impl TimelineLane {
    /// Converts a time to a screen x coordinate.
    pub fn x_of(&self, seconds: f32) -> f32 {
        self.left + ((seconds - self.seconds_at_left) * self.pixels_per_second)
    }

    /// Converts a screen x coordinate to a time; the time at the left edge when
    /// the scale is not positive.
    pub fn seconds_at(&self, x: f32) -> f32 {
        if self.pixels_per_second <= 0.0 {
            self.seconds_at_left
        } else {
            self.seconds_at_left + ((x - self.left) / self.pixels_per_second)
        }
    }
}

/// The step and bounds that times snap to when snapping is on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SnapGrid {
    /// The snapping step in seconds.
    pub step_seconds: f32,
    /// The clip length that times are clamped to.
    pub duration_seconds: f32,
    /// Whether times round to the step.
    pub snap: bool,
}

/// Whether the playhead is advancing and in which direction (1 forwards, -1
/// backwards).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlaybackState {
    /// Whether the playhead advances.
    pub playing: bool,
    /// The direction of advance.
    pub direction: f32,
}

impl Default for PlaybackState {
    /// Stopped, facing forwards.
    fn default() -> Self {
        Self {
            playing: false,
            direction: 1.0,
        }
    }
}

/// A track index and the time at which a key is inserted.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct KeySlot {
    /// The track index.
    pub track: usize,
    /// The time in seconds.
    pub time: f32,
}

/// Clamps a time to the clip and, when enabled, rounds it to the step.
pub fn snap_seconds(seconds: f32, grid: SnapGrid) -> f32 {
    let clamped = clamp(seconds, 0.0, grid.duration_seconds);
    if !grid.snap {
        return clamped;
    }
    let step = max(grid.step_seconds, 0.001);
    clamp((clamped / step).round() * step, 0.0, grid.duration_seconds)
}

/// Moves the playhead according to the clip's loop mode; stops at the end of a
/// non-looping clip and reverses at the ends when ping-ponging.
pub fn advance_playhead(
    position: f32,
    delta_seconds: f32,
    clip: &Clip,
    playback: &mut PlaybackState,
) -> f32 {
    let length = max(clip.duration, 0.0);
    if !playback.playing || length <= 0.0 {
        return clamp(position, 0.0, length);
    }
    if clip.loop_mode != LoopMode::PingPong {
        playback.direction = 1.0;
    }
    let mut moved = position + (delta_seconds * playback.direction);
    match clip.loop_mode {
        LoopMode::None => {
            if moved >= length {
                moved = length;
                playback.playing = false;
            }
        }
        LoopMode::Linear => {
            moved %= length;
            if moved < 0.0 {
                moved += length;
            }
        }
        LoopMode::PingPong => {
            if moved > length {
                moved = length;
                playback.direction = -playback.direction;
            } else if moved < 0.0 {
                moved = 0.0;
                playback.direction = -playback.direction;
            }
        }
    }
    clamp(moved, 0.0, length)
}

/// Picks the smallest ruler tick interval that is at least 56 pixels wide.
pub fn tick_spacing(pixels_per_second: f32) -> f32 {
    const CHOICES: [f32; 8] = [0.05, 0.1, 0.25, 0.5, 1.0, 2.0, 5.0, 10.0];
    CHOICES
        .iter()
        .copied()
        .find(|choice| choice * pixels_per_second >= 56.0)
        .unwrap_or(10.0)
}
