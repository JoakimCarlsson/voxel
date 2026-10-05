//! A Schroeder reverberator: four damped comb filters feeding two allpass
//! filters.

use crate::stream::StereoFrame;
use voxel_math::clamp;

/// The comb filter delays in frames at 44.1 kHz.
const COMB_LENGTHS: [usize; 4] = [1557, 1617, 1491, 1422];

/// The allpass filter delays in frames at 44.1 kHz.
const ALLPASS_LENGTHS: [usize; 2] = [225, 341];

/// The reverb shaping that comes from the environment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReverbSettings {
    /// The level sent to the reverb.
    pub send: f32,
    /// How long the tail takes to fade, in seconds.
    pub decay_seconds: f32,
    /// How much high frequency the tail loses.
    pub damping: f32,
}

impl Default for ReverbSettings {
    /// No send, a 1.2 second decay and moderate damping.
    fn default() -> Self {
        Self {
            send: 0.0,
            decay_seconds: 1.2,
            damping: 0.5,
        }
    }
}

/// A damped comb filter.
#[derive(Clone, Debug, Default)]
struct Comb {
    /// The delay line.
    line: Vec<f32>,
    /// The next position in the line.
    cursor: usize,
    /// The low-pass state of the feedback.
    store: f32,
}

/// An allpass filter.
#[derive(Clone, Debug, Default)]
struct Allpass {
    /// The delay line.
    line: Vec<f32>,
    /// The next position in the line.
    cursor: usize,
}

/// The reverberator.
#[derive(Clone, Debug)]
pub struct Reverb {
    /// The comb filters.
    combs: Vec<Comb>,
    /// The allpass filters.
    allpasses: Vec<Allpass>,
    /// The comb feedback gain.
    feedback: f32,
    /// The comb damping.
    damping: f32,
}

impl Default for Reverb {
    /// Creates a reverberator with empty delay lines.
    fn default() -> Self {
        Self {
            combs: vec![Comb::default(); COMB_LENGTHS.len()],
            allpasses: vec![Allpass::default(); ALLPASS_LENGTHS.len()],
            feedback: 0.84,
            damping: 0.2,
        }
    }
}

/// The delay length at a sample rate.
fn scaled(length: usize, scale: f32) -> usize {
    (length as f32 * scale) as usize
}

impl Reverb {
    /// Sizes the delay lines for a sample rate, clearing any that change.
    pub fn resize(&mut self, sample_rate: u32) {
        let scale = sample_rate as f32 / 44100.0;
        for (comb, &base) in self.combs.iter_mut().zip(&COMB_LENGTHS) {
            let length = scaled(base, scale);
            if comb.line.len() != length {
                comb.line = vec![0.0; length.max(1)];
                comb.cursor = 0;
                comb.store = 0.0;
            }
        }
        for (allpass, &base) in self.allpasses.iter_mut().zip(&ALLPASS_LENGTHS) {
            let length = scaled(base, scale);
            if allpass.line.len() != length {
                allpass.line = vec![0.0; length.max(1)];
                allpass.cursor = 0;
            }
        }
    }

    /// Sets the decay and damping from the environment's reverb.
    pub fn configure(&mut self, settings: &ReverbSettings) {
        let decay = clamp(settings.decay_seconds, 0.05, 12.0);
        self.feedback = clamp(1.0 - (0.45 / decay), 0.1, 0.96);
        self.damping = clamp(settings.damping, 0.0, 0.98);
    }

    /// Processes one input sample into a stereo frame.
    pub fn process(&mut self, input: f32) -> StereoFrame {
        let mut accumulated = 0.0_f32;
        for comb in &mut self.combs {
            if comb.line.is_empty() {
                continue;
            }
            let sampled = comb.line[comb.cursor];
            comb.store = (sampled * (1.0 - self.damping)) + (comb.store * self.damping);
            comb.line[comb.cursor] = input + (comb.store * self.feedback);
            comb.cursor = (comb.cursor + 1) % comb.line.len();
            accumulated += sampled;
        }
        let mut value = accumulated * 0.25;
        for allpass in &mut self.allpasses {
            if allpass.line.is_empty() {
                continue;
            }
            let sampled = allpass.line[allpass.cursor];
            let output = sampled - value;
            allpass.line[allpass.cursor] = value + (sampled * 0.5);
            allpass.cursor = (allpass.cursor + 1) % allpass.line.len();
            value = output;
        }
        StereoFrame {
            left: value,
            right: -value,
        }
    }
}
