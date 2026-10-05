//! The environment of the listener, the mix blend, and what both mean for the
//! buses and the reverb.

use voxel_math::{Vec3, clamp, max, min};

use super::World;
use crate::mix::{Mix, MixBus, blend as blend_mix};
use crate::mixer::Command;
use crate::world::input::{BusInput, ZoneInput};
use crate::zone::{Environment, blend};

/// Moves `current` toward `target` over `seconds`, given `delta` elapsed.
fn smoothed(current: f32, target: f32, delta: f32, seconds: f32) -> f32 {
    if seconds <= 0.0 || delta <= 0.0 {
        return target;
    }
    let step = clamp(delta / seconds, 0.0, 1.0);
    current + ((target - current) * step)
}

/// Moves a source's obstruction toward its target.
pub(super) fn smooth(current: f32, target: f32, delta: f32, seconds: f32) -> f32 {
    smoothed(current, target, delta, seconds)
}

impl World {
    /// Blends toward a mix over `seconds`; instantly when it is zero.
    pub fn set_mix(&mut self, mix: Mix, seconds: f32) {
        self.mix_from = self.mix_now.clone();
        self.mix_to = mix;
        self.mix_seconds = max(seconds, 0.0);
        self.mix_elapsed = 0.0;
        self.mix_running = true;
        if self.mix_seconds <= 0.0 {
            self.mix_now = self.mix_to.clone();
            self.mix_running = false;
            self.buses_dirty = true;
        }
    }

    /// Blends every overlay of the current mix back to rest.
    pub fn clear_mix(&mut self, seconds: f32) {
        let rest = Mix {
            name: Vec::new(),
            master_gain: 1.0,
            buses: self
                .mix_now
                .buses
                .iter()
                .map(|entry| MixBus::rest(entry.bus))
                .collect(),
        };
        self.set_mix(rest, seconds);
    }

    /// The mix applied now.
    pub fn mix(&self) -> &Mix {
        &self.mix_now
    }

    /// The mix being blended toward.
    pub fn target_mix(&self) -> &Mix {
        &self.mix_to
    }

    /// Reports whether a blend is running.
    pub fn mixing(&self) -> bool {
        self.mix_running
    }

    /// Advances the running blend and marks the buses for resending.
    pub(super) fn advance_mix(&mut self, delta: f32) {
        if !self.mix_running {
            return;
        }
        self.mix_elapsed += delta;
        let weight = if self.mix_seconds <= 0.0 {
            1.0
        } else {
            clamp(self.mix_elapsed / self.mix_seconds, 0.0, 1.0)
        };
        self.mix_now = blend_mix(&self.mix_from, &self.mix_to, weight);
        self.buses_dirty = true;
        if weight >= 1.0 {
            self.mix_now = self.mix_to.clone();
            self.mix_running = false;
        }
    }

    /// The master gain of the current mix.
    pub(super) fn mix_master(&self) -> f32 {
        max(self.mix_now.master_gain, 0.0)
    }

    /// Sends every bus's settings to the mixer, combined with the mix overlay
    /// and the environment's damping.
    pub(super) fn publish_buses(&mut self, buses: &[BusInput]) {
        for (index, bus) in buses.iter().enumerate() {
            let mut settings = bus.settings;
            if let Some(overlay) = self.mix_now.find(bus.id) {
                settings.gain *= max(overlay.gain, 0.0);
                settings.low_pass = min(settings.low_pass, clamp(overlay.low_pass, 0.0, 1.0));
                settings.reverb_send = clamp(settings.reverb_send + overlay.reverb_send, 0.0, 1.0);
            }
            if bus.id != self.master {
                settings.low_pass = min(
                    settings.low_pass,
                    1.0 - self.environment.high_frequency_damping,
                );
            }
            self.push(Command::Bus {
                bus: index as u32,
                settings,
            });
        }
        self.buses_dirty = false;
    }

    /// Sends the environment's reverb to the mixer when it changed.
    pub(super) fn publish_reverb(&mut self) {
        let wanted = crate::reverb::ReverbSettings {
            send: self.environment.reverb_send,
            decay_seconds: self.environment.reverb_decay_seconds,
            damping: self.environment.reverb_damping,
        };
        if wanted == self.published_reverb {
            return;
        }
        self.published_reverb = wanted;
        self.push(Command::Reverb(wanted));
    }

    /// Blends the zones around the listener into a target environment and
    /// smooths the current one toward it.
    pub(super) fn evaluate_environment(
        &mut self,
        delta: f32,
        listener_position: Vec3,
        zones: &[ZoneInput],
        default_environment: Environment,
    ) {
        let mut target = default_environment;
        let mut transition = 0.0_f32;
        let mut exclusive_priority = 0;
        let mut has_exclusive = false;
        for zone in zones {
            if !zone.volume.enabled || !zone.exclusive {
                continue;
            }
            if zone.volume.weight_at(listener_position) <= 0.0 {
                continue;
            }
            if !has_exclusive || zone.priority > exclusive_priority {
                has_exclusive = true;
                exclusive_priority = zone.priority;
            }
        }
        let mut ordered: Vec<&ZoneInput> = zones.iter().collect();
        ordered.sort_by_key(|zone| (zone.priority, zone.handle.index, zone.handle.generation));
        for zone in ordered {
            if !zone.volume.enabled {
                continue;
            }
            if has_exclusive && !zone.exclusive && exclusive_priority > zone.priority {
                continue;
            }
            let weight = zone.volume.weight_at(listener_position);
            if weight <= 0.0 {
                continue;
            }
            target = blend(&target, &zone.environment, weight);
            transition = max(transition, zone.transition_seconds);
        }
        let previous_damping = self.environment.high_frequency_damping;
        let current = &mut self.environment;
        current.reverb_send = smoothed(current.reverb_send, target.reverb_send, delta, transition);
        current.reverb_decay_seconds = smoothed(
            current.reverb_decay_seconds,
            target.reverb_decay_seconds,
            delta,
            transition,
        );
        current.reverb_damping = smoothed(
            current.reverb_damping,
            target.reverb_damping,
            delta,
            transition,
        );
        current.high_frequency_damping = smoothed(
            current.high_frequency_damping,
            target.high_frequency_damping,
            delta,
            transition,
        );
        current.ambient_gain =
            smoothed(current.ambient_gain, target.ambient_gain, delta, transition);
        if (previous_damping - current.high_frequency_damping).abs() > 1e-4 {
            self.buses_dirty = true;
        }
    }
}
