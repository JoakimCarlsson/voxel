//! Conversions between decibels and gain, seconds and frames, and bus names
//! and their identifiers.

/// The decibel level at and below which a sound is silent.
const SILENCE_DECIBELS: f32 = -80.0;

/// The FNV-1a offset basis for 32 bits.
const FNV_OFFSET: u32 = 2_166_136_261;

/// The FNV-1a prime for 32 bits.
const FNV_PRIME: u32 = 16_777_619;

/// Converts decibels to a linear gain; silence at or below -80 dB.
pub fn decibels_to_gain(decibels: f32) -> f32 {
    if decibels <= SILENCE_DECIBELS {
        return 0.0;
    }
    10.0_f32.powf(decibels / 20.0)
}

/// Converts a linear gain to decibels, floored at -80 dB.
pub fn gain_to_decibels(gain: f32) -> f32 {
    if gain <= 0.0 {
        return SILENCE_DECIBELS;
    }
    voxel_math::max(SILENCE_DECIBELS, 20.0 * gain.log10())
}

/// Converts a duration to a frame count at a sample rate, rounding half away
/// from zero; a non-positive duration or a zero rate gives zero frames.
pub fn frames_from_seconds(seconds: f64, sample_rate: u32) -> i64 {
    if seconds <= 0.0 || sample_rate == 0 {
        return 0;
    }
    (seconds * f64::from(sample_rate)).round() as i64
}

/// Converts a frame count to seconds at a sample rate; zero for a zero rate.
pub fn seconds_from_frames(frames: i64, sample_rate: u32) -> f64 {
    if sample_rate == 0 {
        return 0.0;
    }
    frames as f64 / f64::from(sample_rate)
}

/// Hashes a bus name to its identifier, ignoring ASCII case; never zero.
pub fn bus_id(name: &[u8]) -> u32 {
    let hash = name.iter().fold(FNV_OFFSET, |hash, byte| {
        (hash ^ u32::from(byte.to_ascii_lowercase())).wrapping_mul(FNV_PRIME)
    });
    if hash == 0 { FNV_PRIME } else { hash }
}
