//! The weighted blend of every sample that targets one property.

use voxel_math::{Quat, Vec3};

use crate::clip::{Clip, Track, TrackKind};
use crate::sample::{Sample, sample_flag, sample_rotation, sample_vector};

/// The weighted blend of every sample of one target and property.
pub(crate) struct Accumulator {
    /// The entity path the property belongs to.
    target: String,
    /// The property.
    kind: TrackKind,
    /// The weighted sum of position or scale samples.
    vector: Vec3,
    /// The running spherical blend of rotation samples.
    rotation: Quat,
    /// The flag of the heaviest contributor.
    flag: bool,
    /// The sum of the weights.
    weight: f32,
    /// The weight of the heaviest flag contributor.
    best: f32,
}

/// The accumulators of one advance.
#[derive(Default)]
pub(crate) struct Blend {
    /// One accumulator per target and property, in order of first sample.
    accumulators: Vec<Accumulator>,
}

impl Blend {
    /// Starts a new blend.
    pub(crate) fn clear(&mut self) {
        self.accumulators.clear();
    }

    /// The index of the accumulator of a property, creating it when absent.
    fn slot(&mut self, target: &str, kind: TrackKind) -> usize {
        let found = self
            .accumulators
            .iter()
            .position(|candidate| candidate.kind == kind && candidate.target == target);
        if let Some(index) = found {
            return index;
        }
        self.accumulators.push(Accumulator {
            target: target.to_owned(),
            kind,
            vector: Vec3::default(),
            rotation: Quat::IDENTITY,
            flag: true,
            weight: 0.0,
            best: 0.0,
        });
        self.accumulators.len() - 1
    }

    /// Adds a weighted position or scale sample of a track.
    fn add_vector(&mut self, track: &Track, time: f32, weight: f32) {
        let index = self.slot(&track.target, track.kind);
        let value = sample_vector(
            &track.keys,
            track.interpolation,
            time,
            track.kind.rest_vector(),
        );
        if let Some(found) = self.accumulators.get_mut(index) {
            found.vector = found.vector + (value * weight);
            found.weight += weight;
        }
    }

    /// Blends a rotation sample of a track in by spherical interpolation.
    fn add_rotation(&mut self, track: &Track, time: f32, weight: f32) {
        let index = self.slot(&track.target, track.kind);
        let value = sample_rotation(&track.keys, track.interpolation, time, Quat::IDENTITY);
        if let Some(found) = self.accumulators.get_mut(index) {
            let total = found.weight + weight;
            found.rotation = if found.weight <= 0.0 {
                value
            } else {
                found
                    .rotation
                    .slerp(value, if total > 0.0 { weight / total } else { 0.0 })
            };
            found.weight = total;
        }
    }

    /// Takes a flag sample of a track when it outweighs those so far.
    fn add_flag(&mut self, track: &Track, time: f32, weight: f32) {
        let index = self.slot(&track.target, track.kind);
        if let Some(found) = self.accumulators.get_mut(index) {
            if weight > found.best {
                found.flag = sample_flag(&track.keys, time, true);
                found.best = weight;
            }
            found.weight += weight;
        }
    }

    /// Accumulates every enabled track of a clip at a position. Tracks of
    /// `skip_target` are left to root motion, except active tracks; an empty
    /// target skips none.
    pub(crate) fn add_clip(&mut self, clip: &Clip, position: f32, skip_target: &str, weight: f32) {
        if weight <= 0.0 {
            return;
        }
        for track in &clip.tracks {
            if !track.enabled || track.kind == TrackKind::Event {
                continue;
            }
            if !skip_target.is_empty()
                && track.target == skip_target
                && track.kind != TrackKind::Active
            {
                continue;
            }
            match track.kind {
                TrackKind::Position | TrackKind::Scale => self.add_vector(track, position, weight),
                TrackKind::Rotation => self.add_rotation(track, position, weight),
                TrackKind::Active => self.add_flag(track, position, weight),
                TrackKind::Event => {}
            }
        }
    }

    /// Accumulates a captured pose.
    pub(crate) fn add_capture(&mut self, samples: &[Sample], weight: f32) {
        if weight <= 0.0 {
            return;
        }
        for sample in samples {
            let index = self.slot(&sample.target, sample.kind);
            let Some(found) = self.accumulators.get_mut(index) else {
                continue;
            };
            let total = found.weight + weight;
            match sample.kind {
                TrackKind::Position | TrackKind::Scale => {
                    found.vector = found.vector + (sample.vector * weight);
                }
                TrackKind::Rotation => {
                    found.rotation = if found.weight <= 0.0 {
                        sample.rotation
                    } else {
                        found.rotation.slerp(
                            sample.rotation,
                            if total > 0.0 { weight / total } else { 0.0 },
                        )
                    };
                }
                TrackKind::Active => {
                    if weight > found.best {
                        found.flag = sample.flag;
                        found.best = weight;
                    }
                }
                TrackKind::Event => {}
            }
            found.weight = total;
        }
    }

    /// Converts the accumulators into output samples.
    pub(crate) fn emit(&self, samples: &mut Vec<Sample>) {
        for accumulator in &self.accumulators {
            if accumulator.weight <= 0.0 {
                continue;
            }
            samples.push(Sample {
                target: accumulator.target.clone(),
                kind: accumulator.kind,
                vector: accumulator.vector / accumulator.weight,
                rotation: accumulator.rotation.normalized(),
                flag: accumulator.flag,
            });
        }
    }
}
