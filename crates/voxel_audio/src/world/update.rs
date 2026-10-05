//! The per-frame update: velocities, environment, playback parameters, voice
//! arbitration, streaming, and everything the mixer is told.

use std::collections::HashMap;

use voxel_math::{Vec3, clamp, max};

use super::environment::smooth;
use super::{MINIMUM_AUDIBLE_GAIN, World};
use crate::handle::Handle;
use crate::mixer::{Command, VoiceParameters};
use crate::spatial::{SpatialInput, spatialize};
use crate::world::Backend;
use crate::world::input::{
    ListenerInput, ListenerOutput, SourceInput, SourceOutput, UpdateInput, UpdateOutput,
};

/// The velocity of a source or listener: the one supplied this frame, or the
/// movement since the previous update divided by the time between them.
fn derived_velocity(
    supplied: bool,
    has_previous: bool,
    velocity: Vec3,
    origin: Vec3,
    previous: Vec3,
    delta: f32,
) -> Vec3 {
    if supplied {
        return velocity;
    }
    if has_previous && delta > 0.0 {
        (origin - previous) / delta
    } else {
        Vec3::default()
    }
}

impl World {
    /// Advances the world by `input.delta` seconds and returns what it derived
    /// for the caller's sources and listeners.
    pub fn update(&mut self, input: &UpdateInput) -> UpdateOutput {
        let delta = max(input.delta, 0.0);

        self.drain_events();
        self.reap();

        let outputs = UpdateOutput {
            sources: input
                .sources
                .iter()
                .map(|source| Self::refresh_source(source, delta, input))
                .collect(),
            listeners: input
                .listeners
                .iter()
                .map(|listener| ListenerOutput {
                    velocity: derived_velocity(
                        listener.velocity_supplied,
                        listener.has_previous,
                        listener.velocity,
                        listener.transform.origin,
                        listener.previous_origin,
                        delta,
                    ),
                })
                .collect(),
        };
        let active = input
            .listeners
            .iter()
            .zip(&outputs.listeners)
            .find(|(listener, _)| listener.handle == input.active_listener);
        let listener_position = active.map_or(Vec3::default(), |(l, _)| l.transform.origin);

        self.advance_mix(delta);
        self.evaluate_environment(
            delta,
            listener_position,
            input.zones,
            input.default_environment,
        );

        let listener_gain = match active {
            Some((listener, _)) if listener.enabled => listener.gain,
            _ => 0.0,
        };
        let rate = f64::from(self.config.sample_rate);
        let sources: HashMap<Handle, usize> = input
            .sources
            .iter()
            .enumerate()
            .map(|(index, source)| (source.handle, index))
            .collect();

        let live = self.live.clone();
        for &handle in &live {
            self.refresh_playback(handle, input, &outputs, &sources, active, listener_gain);
        }

        let mut wanted: Vec<Handle> = live
            .iter()
            .copied()
            .filter(|&handle| {
                self.playbacks
                    .get(handle)
                    .is_some_and(|playback| !playback.finished)
            })
            .collect();
        wanted.sort_by(|&a, &b| {
            let (Some(first), Some(second)) = (self.playbacks.get(a), self.playbacks.get(b)) else {
                return std::cmp::Ordering::Equal;
            };
            second
                .priority
                .cmp(&first.priority)
                .then(second.audibility.total_cmp(&first.audibility))
                .then((a.index, a.generation).cmp(&(b.index, b.generation)))
        });

        let bus_ids: Vec<u32> = input.buses.iter().map(|bus| bus.id).collect();
        let bus_index = |id: u32| -> u32 {
            bus_ids
                .iter()
                .position(|&known| known == id)
                .map_or(0, |index| index as u32)
        };
        self.arbitrate(&wanted, &bus_index);

        for &handle in &live {
            self.advance_playback(handle, delta, rate);
        }

        let master = if self.suspended {
            0.0
        } else {
            self.master_gain * self.mix_master()
        };
        self.push(Command::Master(master));
        self.push(Command::Suspend(self.suspended));
        self.buses_dirty |= input.buses_dirty;
        if self.buses_dirty {
            self.publish_buses(input.buses);
        }
        self.publish_reverb();

        self.schedule_queries(listener_position, input.sources, &input.obstruction);

        self.stats.sources = input.sources.len();
        self.stats.voices = self.playbacks.len();
        self.stats.virtual_voices = 0;
        self.stats.audible_voices = 0;
        for &handle in self.playbacks.handles() {
            let Some(playback) = self.playbacks.get(handle) else {
                continue;
            };
            if playback.virtualized {
                self.stats.virtual_voices += 1;
            } else if playback.audibility > MINIMUM_AUDIBLE_GAIN {
                self.stats.audible_voices += 1;
            }
        }

        if self.config.backend == Backend::Null && delta > 0.0 {
            self.mixer.advance((f64::from(delta) * rate) as usize);
        }
        self.stats.rendered_frames = self.mixer.rendered_frames();
        self.drain_events();
        outputs
    }

    /// Derives a source's velocity and smooths its obstruction.
    fn refresh_source(source: &SourceInput, delta: f32, input: &UpdateInput) -> SourceOutput {
        let velocity = derived_velocity(
            source.velocity_supplied,
            source.has_previous,
            source.velocity,
            source.transform.origin,
            source.previous_origin,
            delta,
        );
        let target = source.obstruction;
        let seconds = if target > source.smoothed_obstruction {
            input.obstruction.attack_seconds
        } else {
            input.obstruction.release_seconds
        };
        SourceOutput {
            velocity,
            smoothed_obstruction: smooth(source.smoothed_obstruction, target, delta, seconds),
        }
    }

    /// Recomputes a playback's mixer parameters from its source, the listener
    /// and the environment.
    fn refresh_playback(
        &mut self,
        handle: Handle,
        input: &UpdateInput,
        outputs: &UpdateOutput,
        sources: &HashMap<Handle, usize>,
        listener: Option<(&ListenerInput, &ListenerOutput)>,
        listener_gain: f32,
    ) {
        let master = self.master;
        let ambient = self.ambient;
        let environment = self.environment;
        let Some(playback) = self.playbacks.get_mut(handle) else {
            return;
        };
        let source = sources
            .get(&playback.source)
            .and_then(|&index| input.sources.get(index).zip(outputs.sources.get(index)));
        if playback.source.is_valid() && source.is_none() {
            playback.finished = true;
            return;
        }
        if let Some((authored, derived)) = source {
            playback.transform = authored.transform;
            playback.velocity = derived.velocity;
            playback.bus = if authored.bus != 0 {
                authored.bus
            } else {
                master
            };
            playback.looping = authored.looping;
            playback.spatial = authored.spatial;
            playback.doppler = authored.doppler;
            playback.doppler_scale = authored.doppler_scale;
            playback.priority = authored.priority;
            playback.attenuation = authored.attenuation;
            playback.cone = authored.cone;
        }
        if !self.clips.contains(playback.clip) {
            playback.finished = true;
            return;
        }

        let mut parameters = VoiceParameters {
            spatial: playback.spatial,
            ..VoiceParameters::default()
        };
        let mut gain = playback.gain * listener_gain;
        let mut rate_scale = playback.pitch;
        if let (true, Some((listener, derived))) = (playback.spatial, listener) {
            let spatial = spatialize(&SpatialInput {
                listener_position: listener.transform.origin,
                listener_forward: -listener.transform.basis.z,
                listener_right: listener.transform.basis.x,
                listener_velocity: derived.velocity,
                source_position: playback.transform.origin,
                source_forward: -playback.transform.basis.z,
                source_velocity: playback.velocity,
                attenuation: playback.attenuation,
                cone: playback.cone,
                doppler: playback.doppler,
                doppler_scale: playback.doppler_scale,
            });
            parameters.gain_left = spatial.gain_left * gain;
            parameters.gain_right = spatial.gain_right * gain;
            rate_scale *= spatial.rate;
            gain *= spatial.gain;
        } else {
            parameters.gain_left = gain;
            parameters.gain_right = gain;
        }

        let obstruction = match source {
            Some((authored, derived)) if authored.occlusion_enabled => derived.smoothed_obstruction,
            _ => 0.0,
        };
        if obstruction > 0.0 {
            let direct = 1.0 - (obstruction * (1.0 - input.obstruction.direct_gain));
            parameters.gain_left *= direct;
            parameters.gain_right *= direct;
            gain *= direct;
        }
        if playback.bus == ambient {
            let ambient_gain = max(environment.ambient_gain, 0.0);
            parameters.gain_left *= ambient_gain;
            parameters.gain_right *= ambient_gain;
            gain *= ambient_gain;
        }

        parameters.rate = clamp(rate_scale, 0.01, 8.0);
        parameters.low_pass = clamp(
            1.0 - (obstruction * (1.0 - input.obstruction.low_pass)),
            0.02,
            1.0,
        );
        parameters.reverb_send = clamp(playback.reverb_send + environment.reverb_send, 0.0, 1.0);
        playback.parameters = parameters;
        playback.audibility = max(0.0, gain);
    }

    /// Keeps a playback's stream filled and its position moving.
    fn advance_playback(&mut self, handle: Handle, delta: f32, rate: f64) {
        let suspended = self.suspended;
        let Some(playback) = self.playbacks.get(handle) else {
            return;
        };
        if playback.finished {
            return;
        }
        if playback.has_ring && !playback.paused && !suspended {
            self.pump(handle);
        }
        let Some(playback) = self.playbacks.get_mut(handle) else {
            return;
        };
        if playback.paused || suspended {
            return;
        }
        let Some(slot) = self.clips.get(playback.clip) else {
            return;
        };
        let advance = f64::from(delta)
            * rate
            * f64::from(playback.parameters.rate)
            * (f64::from(slot.info.sample_rate) / rate);
        playback.position += advance;
        let frames = slot.info.frames as f64;
        if frames > 0.0 && playback.position >= frames {
            if playback.looping {
                playback.position %= frames;
            } else if playback.virtualized {
                playback.finished = true;
            } else {
                playback.position = frames;
            }
        }
    }
}
