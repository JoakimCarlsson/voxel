//! Decoded clips: what they are, how big they are, and how they are made.

use std::f64::consts::PI;

use crate::units::seconds_from_frames;

/// The sample rate used when none is given.
pub const DEFAULT_SAMPLE_RATE: u32 = 48_000;

/// A clip streams once it is this long.
const STREAM_THRESHOLD_SECONDS: f64 = 12.0;

/// A clip streams once its decoded size reaches this many bytes.
const STREAM_THRESHOLD_BYTES: usize = 2 << 20;

/// The encoding of an audio file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Format {
    /// Not a recognised format.
    #[default]
    Unknown,
    /// RIFF WAVE.
    Wav,
    /// FLAC.
    Flac,
    /// MPEG layer III.
    Mp3,
}

impl Format {
    /// The format named by a path's extension, ignoring ASCII case.
    pub fn of(path: &std::path::Path) -> Self {
        let extension = path
            .extension()
            .map(|extension| extension.to_string_lossy().to_ascii_lowercase());
        match extension.as_deref() {
            Some("wav") => Self::Wav,
            Some("flac") => Self::Flac,
            Some("mp3") => Self::Mp3,
            _ => Self::Unknown,
        }
    }

    /// The lower-case name of the format.
    pub fn key(self) -> &'static str {
        match self {
            Self::Wav => "wav",
            Self::Flac => "flac",
            Self::Mp3 => "mp3",
            Self::Unknown => "unknown",
        }
    }
}

/// How a clip is loaded for playback.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StreamPolicy {
    /// Stream long clips and decode short ones.
    Automatic,
    /// Decode the whole clip up front.
    Decompressed,
    /// Decode while playing.
    Stream,
}

/// The shape of a clip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClipInfo {
    /// The file format the clip came from.
    pub format: Format,
    /// Frames per second.
    pub sample_rate: u32,
    /// Samples per frame.
    pub channels: u32,
    /// The length in frames.
    pub frames: i64,
    /// How the clip is loaded.
    pub policy: StreamPolicy,
}

impl Default for ClipInfo {
    /// A mono clip of no frames at the default rate.
    fn default() -> Self {
        Self {
            format: Format::Unknown,
            sample_rate: DEFAULT_SAMPLE_RATE,
            channels: 1,
            frames: 0,
            policy: StreamPolicy::Decompressed,
        }
    }
}

impl ClipInfo {
    /// The length in seconds.
    pub fn duration_seconds(&self) -> f64 {
        seconds_from_frames(self.frames, self.sample_rate)
    }

    /// The size of the clip decoded to 32-bit floats, in bytes.
    pub fn byte_size(&self) -> usize {
        (self.frames as usize)
            .wrapping_mul(self.channels as usize)
            .wrapping_mul(size_of::<f32>())
    }
}

/// A fully decoded clip: interleaved float samples.
#[derive(Clone, Debug, Default)]
pub struct Clip {
    /// The shape of the clip.
    info: ClipInfo,
    /// The interleaved samples.
    samples: Vec<f32>,
}

impl Clip {
    /// Creates a clip from interleaved samples. A zero channel count or rate
    /// becomes the default, and a frame count that is not positive or exceeds
    /// the samples becomes what the samples hold.
    pub fn new(mut info: ClipInfo, samples: Vec<f32>) -> Self {
        if info.channels == 0 {
            info.channels = 1;
        }
        if info.sample_rate == 0 {
            info.sample_rate = DEFAULT_SAMPLE_RATE;
        }
        let available = (samples.len() / info.channels as usize) as i64;
        if info.frames <= 0 || info.frames > available {
            info.frames = available;
        }
        Self { info, samples }
    }

    /// The shape of the clip.
    pub fn info(&self) -> &ClipInfo {
        &self.info
    }

    /// The interleaved samples.
    pub fn samples(&self) -> &[f32] {
        &self.samples
    }

    /// The length in frames.
    pub fn frames(&self) -> i64 {
        self.info.frames
    }

    /// Samples per frame.
    pub fn channels(&self) -> u32 {
        self.info.channels
    }

    /// Frames per second.
    pub fn sample_rate(&self) -> u32 {
        self.info.sample_rate
    }

    /// One sample, or silence outside the clip.
    pub fn sample(&self, frame: i64, channel: u32) -> f32 {
        if frame < 0 || frame >= self.info.frames || channel >= self.info.channels {
            return 0.0;
        }
        let index = frame as usize * self.info.channels as usize + channel as usize;
        self.samples.get(index).copied().unwrap_or(0.0)
    }
}

/// The policy a clip is loaded with: a requested one, or for `Automatic` a
/// choice by the clip's length and size.
pub fn resolved_stream_policy(requested: StreamPolicy, info: &ClipInfo) -> StreamPolicy {
    if requested != StreamPolicy::Automatic {
        return requested;
    }
    if info.duration_seconds() >= STREAM_THRESHOLD_SECONDS
        || info.byte_size() >= STREAM_THRESHOLD_BYTES
    {
        StreamPolicy::Stream
    } else {
        StreamPolicy::Decompressed
    }
}

/// A sine tone to synthesise.
#[derive(Clone, Copy, Debug)]
pub struct Tone {
    /// The frequency in hertz.
    pub frequency_hz: f32,
    /// The duration in seconds.
    pub seconds: f64,
    /// Frames per second; zero means the default.
    pub sample_rate: u32,
    /// Samples per frame; zero means one.
    pub channels: u32,
}

/// Synthesises a sine tone.
pub fn tone(tone: &Tone) -> Clip {
    let rate = if tone.sample_rate == 0 {
        DEFAULT_SAMPLE_RATE
    } else {
        tone.sample_rate
    };
    let channels = if tone.channels == 0 { 1 } else { tone.channels };
    let seconds = if 0.0 < tone.seconds {
        tone.seconds
    } else {
        0.0
    };
    let frames = (seconds * f64::from(rate)) as i64;
    let step = 2.0 * PI * f64::from(tone.frequency_hz) / f64::from(rate);
    let mut samples = Vec::with_capacity(frames as usize * channels as usize);
    for frame in 0..frames {
        let value = (step * frame as f64).sin() as f32;
        samples.extend(std::iter::repeat_n(value, channels as usize));
    }
    let info = ClipInfo {
        format: Format::Wav,
        sample_rate: rate,
        channels,
        frames,
        policy: StreamPolicy::Decompressed,
    };
    Clip::new(info, samples)
}
