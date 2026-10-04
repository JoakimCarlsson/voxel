//! Starting playbacks and controlling them.

use voxel_math::{Transform, Vec3, clamp, max};

use super::{PlaybackSlot, PlaybackState, PlaybackStatus, World};
use crate::handle::Handle;
use crate::mixer::{Command, VoiceParameters};
use crate::spatial::{Attenuation, Cone};
use crate::world::input::{OneShot, SourcePlay};

impl World {
    /// Starts a playback of a source's resource, beginning at the clock frame
    /// `start`. Returns the invalid handle when the resource has no clip to
    /// play.
    pub fn play_source(&mut self, source: &SourcePlay, start: i64) -> Handle {
        let (clip, selection) = self.clip_of(source.resource);
        if !clip.is_valid() || !self.clips.contains(clip) {
            return Handle::default();
        }
        let bus = if source.bus != 0 {
            source.bus
        } else {
            self.master
        };
        let playback = PlaybackSlot {
            source: source.source,
            clip,
            bus,
            looping: source.looping,
            spatial: source.spatial,
            doppler: source.doppler,
            doppler_scale: source.doppler_scale,
            gain: source.gain * selection.gain,
            pitch: source.pitch * selection.pitch,
            priority: source.priority,
            reverb_send: source.reverb_send,
            attenuation: source.attenuation,
            cone: source.cone,
            transform: source.transform,
            start,
            ..Self::blank_playback()
        };
        self.retain(clip);
        self.playbacks.insert(playback)
    }

    /// Starts a playback that belongs to no source.
    pub fn play_one_shot(&mut self, shot: &OneShot) -> Handle {
        let (clip, selection) = self.clip_of(shot.resource);
        if !clip.is_valid() || !self.clips.contains(clip) {
            return Handle::default();
        }
        let bus = if shot.bus != 0 { shot.bus } else { self.master };
        let mut transform = Self::blank_playback().transform;
        transform.origin = shot.position;
        let playback = PlaybackSlot {
            clip,
            bus,
            spatial: shot.spatial,
            gain: max(shot.gain, 0.0) * selection.gain,
            pitch: clamp(shot.pitch, 0.01, 8.0) * selection.pitch,
            priority: shot.priority,
            reverb_send: clamp(shot.reverb_send, 0.0, 1.0),
            attenuation: shot.attenuation,
            transform,
            velocity: shot.velocity,
            ..Self::blank_playback()
        };
        self.retain(clip);
        self.playbacks.insert(playback)
    }

    /// A playback with the defaults of a fresh one.
    fn blank_playback() -> PlaybackSlot {
        PlaybackSlot {
            source: Handle::default(),
            clip: Handle::default(),
            bus: 0,
            voice: 0,
            generation: 0,
            looping: false,
            paused: false,
            finished: false,
            virtualized: false,
            has_voice: false,
            spatial: true,
            doppler: false,
            doppler_scale: 1.0,
            gain: 1.0,
            pitch: 1.0,
            reverb_send: 0.0,
            priority: 0,
            start: 0,
            attenuation: Attenuation {
                rolloff: crate::spatial::Rolloff::InverseDistance,
                minimum_distance: 1.0,
                maximum_distance: 100.0,
            },
            cone: Cone {
                inner_degrees: 360.0,
                outer_degrees: 360.0,
                outer_gain: 0.0,
            },
            transform: Transform {
                basis: voxel_math::Basis::IDENTITY,
                origin: Vec3::default(),
            },
            velocity: Vec3::default(),
            position: 0.0,
            audibility: 0.0,
            parameters: VoiceParameters::default(),
            stream: None,
            ring: 0,
            has_ring: false,
        }
    }

    /// Pauses a playback.
    pub fn pause(&mut self, handle: Handle) {
        let Some(playback) = self.playbacks.get_mut(handle) else {
            return;
        };
        if playback.paused {
            return;
        }
        playback.paused = true;
        let (has_voice, voice, generation) =
            (playback.has_voice, playback.voice, playback.generation);
        if has_voice {
            self.push(Command::Pause { voice, generation });
        }
    }

    /// Resumes a paused playback.
    pub fn resume(&mut self, handle: Handle) {
        let Some(playback) = self.playbacks.get_mut(handle) else {
            return;
        };
        if !playback.paused {
            return;
        }
        playback.paused = false;
        let (has_voice, voice, generation) =
            (playback.has_voice, playback.voice, playback.generation);
        if has_voice {
            self.push(Command::Resume { voice, generation });
        }
    }

    /// Stops a playback; it is removed at the next update.
    pub fn stop(&mut self, handle: Handle) {
        if let Some(playback) = self.playbacks.get_mut(handle) {
            playback.finished = true;
        }
    }

    /// Stops every playback of a source.
    pub fn stop_source(&mut self, source: Handle) {
        let handles: Vec<Handle> = self.playbacks.handles().to_vec();
        for handle in handles {
            if self
                .playbacks
                .get(handle)
                .is_some_and(|playback| playback.source == source)
            {
                self.stop(handle);
            }
        }
    }

    /// Stops every playback.
    pub fn stop_all(&mut self) {
        let handles: Vec<Handle> = self.playbacks.handles().to_vec();
        for handle in handles {
            self.stop(handle);
        }
    }

    /// What can be said of a playback.
    pub fn status(&self, handle: Handle) -> PlaybackStatus {
        let Some(playback) = self.playbacks.get(handle) else {
            let state = if self.finished.contains(&handle) {
                PlaybackState::Finished
            } else {
                PlaybackState::Invalid
            };
            return PlaybackStatus {
                state,
                virtualized: false,
                position: 0,
            };
        };
        let state = if playback.finished {
            PlaybackState::Finished
        } else if playback.paused {
            PlaybackState::Paused
        } else {
            PlaybackState::Playing
        };
        PlaybackStatus {
            state,
            virtualized: playback.virtualized,
            position: playback.position as i64,
        }
    }

    /// The live playbacks.
    pub fn playback_handles(&self) -> &[Handle] {
        self.playbacks.handles()
    }

    /// The playbacks that finished at the last update.
    pub fn finished_handles(&self) -> &[Handle] {
        &self.finished
    }
}
