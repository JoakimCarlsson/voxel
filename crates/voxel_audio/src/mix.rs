//! A mix: gains and filters applied over the buses, and the blend between two.

use voxel_math::clamp;

/// The overlay a mix applies to one bus.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MixBus {
    /// The bus identifier.
    pub bus: u32,
    /// The gain multiplied in.
    pub gain: f32,
    /// The low-pass cutoff the bus is limited to.
    pub low_pass: f32,
    /// The level added to the bus's reverb send.
    pub reverb_send: f32,
}

impl MixBus {
    /// The overlay that changes nothing.
    pub fn rest(bus: u32) -> Self {
        Self {
            bus,
            gain: 1.0,
            low_pass: 1.0,
            reverb_send: 0.0,
        }
    }
}

/// A named set of bus overlays and a master gain.
#[derive(Clone, Debug, PartialEq)]
pub struct Mix {
    /// The mix name.
    pub name: Vec<u8>,
    /// The master gain.
    pub master_gain: f32,
    /// The bus overlays.
    pub buses: Vec<MixBus>,
}

impl Default for Mix {
    /// An unnamed mix that changes nothing.
    fn default() -> Self {
        Self {
            name: Vec::new(),
            master_gain: 1.0,
            buses: Vec::new(),
        }
    }
}

impl Mix {
    /// The overlay of a bus, if the mix has one.
    pub fn find(&self, bus: u32) -> Option<&MixBus> {
        self.buses.iter().find(|entry| entry.bus == bus)
    }

    /// Adds the overlay of a bus, or replaces the one the mix already has.
    pub fn set(&mut self, bus: u32, overlay: MixBus) {
        let overlay = MixBus { bus, ..overlay };
        match self.buses.iter_mut().find(|entry| entry.bus == bus) {
            Some(entry) => *entry = overlay,
            None => self.buses.push(overlay),
        }
    }
}

/// Interpolates two overlays of the same bus.
fn lerp_bus(bus: u32, from: &MixBus, to: &MixBus, t: f32) -> MixBus {
    MixBus {
        bus,
        gain: from.gain + ((to.gain - from.gain) * t),
        low_pass: from.low_pass + ((to.low_pass - from.low_pass) * t),
        reverb_send: from.reverb_send + ((to.reverb_send - from.reverb_send) * t),
    }
}

/// Blends two mixes; `weight` is clamped to `[0, 1]`. A bus only one mix names
/// blends with the resting overlay.
pub fn blend(from: &Mix, to: &Mix, weight: f32) -> Mix {
    let t = clamp(weight, 0.0, 1.0);
    let mut buses = Vec::new();
    for entry in &from.buses {
        let wanted = to
            .find(entry.bus)
            .copied()
            .unwrap_or(MixBus::rest(entry.bus));
        buses.push(lerp_bus(entry.bus, entry, &wanted, t));
    }
    for entry in &to.buses {
        if from.find(entry.bus).is_none() {
            buses.push(lerp_bus(entry.bus, &MixBus::rest(entry.bus), entry, t));
        }
    }
    Mix {
        name: if t >= 0.5 {
            to.name.clone()
        } else {
            from.name.clone()
        },
        master_gain: from.master_gain + ((to.master_gain - from.master_gain) * t),
        buses,
    }
}
