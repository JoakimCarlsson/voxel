//! The authored objects of an audio world: sources, listeners, zones and buses.

use voxel_math::{Transform, Vec3, clamp, max};

use crate::handle::Handle;
use crate::mixer::BusSettings;
use crate::spatial::{Attenuation, Cone};
use crate::zone::{Environment, ZoneVolume};

/// The names of the buses every world starts with.
pub mod bus_names {
    /// The bus everything reaches.
    pub const MASTER: &str = "master";
    /// The bus of music.
    pub const MUSIC: &str = "music";
    /// The bus of sound effects, which sources play on unless told otherwise.
    pub const EFFECTS: &str = "effects";
    /// The bus of ambience.
    pub const AMBIENT: &str = "ambient";
    /// The bus of interface sounds.
    pub const UI: &str = "ui";

    /// Every builtin bus, master first.
    pub const BUILTIN: [&str; 5] = [MASTER, MUSIC, EFFECTS, AMBIENT, UI];
}

/// What a game or a document says about a source.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SourceSettings {
    /// Whether the source can be heard.
    pub enabled: bool,
    /// The resource it plays.
    pub resource: Handle,
    /// The bus identifier it plays on.
    pub bus: u32,
    /// The linear gain.
    pub gain: f32,
    /// The pitch multiplier.
    pub pitch: f32,
    /// Whether playback wraps.
    pub looping: bool,
    /// Whether the sound is positioned in space.
    pub spatial: bool,
    /// The distance model.
    pub attenuation: Attenuation,
    /// The directional cone.
    pub cone: Cone,
    /// Whether Doppler shifts the pitch.
    pub doppler: bool,
    /// The Doppler strength.
    pub doppler_scale: f32,
    /// The priority when voices are scarce; higher survives longer.
    pub priority: i32,
    /// The reverb send level.
    pub reverb_send: f32,
    /// Whether obstruction queries apply to it.
    pub occlusion_enabled: bool,
}

impl Default for SourceSettings {
    /// An enabled spatial source with no resource, on the master bus.
    fn default() -> Self {
        Self {
            enabled: true,
            resource: Handle::default(),
            bus: 0,
            gain: 1.0,
            pitch: 1.0,
            looping: false,
            spatial: true,
            attenuation: Attenuation::default(),
            cone: Cone::default(),
            doppler: false,
            doppler_scale: 1.0,
            priority: 0,
            reverb_send: 0.0,
            occlusion_enabled: true,
        }
    }
}

impl SourceSettings {
    /// The settings with every value brought into its valid range.
    pub fn clamped(mut self) -> Self {
        self.gain = max(self.gain, 0.0);
        self.pitch = clamp(self.pitch, 0.01, 8.0);
        self.attenuation.minimum_distance = max(self.attenuation.minimum_distance, 0.001);
        self.attenuation.maximum_distance = max(
            self.attenuation.maximum_distance,
            self.attenuation.minimum_distance,
        );
        self.cone.inner_degrees = clamp(self.cone.inner_degrees, 0.0, 360.0);
        self.cone.outer_degrees = clamp(self.cone.outer_degrees, self.cone.inner_degrees, 360.0);
        self.cone.outer_gain = clamp(self.cone.outer_gain, 0.0, 1.0);
        self.doppler_scale = clamp(self.doppler_scale, 0.0, 10.0);
        self.reverb_send = clamp(self.reverb_send, 0.0, 1.0);
        self
    }
}

/// A sound emitter in the world.
#[derive(Clone, Debug)]
pub struct AudioSource {
    /// What the source plays and how.
    pub(super) settings: SourceSettings,
    /// The pose.
    pub(super) transform: Transform,
    /// The pose at the previous update.
    pub(super) previous_origin: Vec3,
    /// The velocity, as last derived or supplied.
    pub(super) velocity: Vec3,
    /// Whether the velocity was supplied for the next update.
    pub(super) velocity_supplied: bool,
    /// Whether there is a previous position.
    pub(super) has_previous: bool,
    /// The obstruction target.
    pub(super) obstruction: f32,
    /// The obstruction as smoothed so far.
    pub(super) smoothed_obstruction: f32,
}

impl AudioSource {
    /// A source with the settings, at the origin.
    pub(super) fn new(settings: SourceSettings) -> Self {
        Self {
            settings: settings.clamped(),
            transform: Transform::IDENTITY,
            previous_origin: Vec3::default(),
            velocity: Vec3::default(),
            velocity_supplied: false,
            has_previous: false,
            obstruction: 0.0,
            smoothed_obstruction: 0.0,
        }
    }

    /// What the source plays and how.
    pub const fn settings(&self) -> &SourceSettings {
        &self.settings
    }

    /// Replaces the settings, bringing them into their valid ranges.
    pub fn set_settings(&mut self, settings: SourceSettings) {
        self.settings = settings.clamped();
    }

    /// Whether the source can be heard.
    pub const fn enabled(&self) -> bool {
        self.settings.enabled
    }

    /// Enables or disables the source.
    pub const fn set_enabled(&mut self, enabled: bool) {
        self.settings.enabled = enabled;
    }

    /// The pose.
    pub const fn transform(&self) -> &Transform {
        &self.transform
    }

    /// Sets the pose; the velocity is derived from the movement unless one is
    /// supplied.
    pub const fn set_transform(&mut self, transform: Transform) {
        self.transform = transform;
    }

    /// Sets the position.
    pub const fn set_position(&mut self, position: Vec3) {
        self.transform.origin = position;
    }

    /// The velocity, in metres per second.
    pub const fn velocity(&self) -> Vec3 {
        self.velocity
    }

    /// Supplies the velocity for Doppler shift instead of deriving it.
    pub const fn set_velocity(&mut self, velocity: Vec3) {
        self.velocity = velocity;
        self.velocity_supplied = true;
    }

    /// Sets the pose without deriving a velocity from the jump.
    pub const fn teleport(&mut self, transform: Transform) {
        self.transform = transform;
        self.previous_origin = transform.origin;
        self.velocity = Vec3::new(0.0, 0.0, 0.0);
        self.has_previous = false;
    }

    /// The obstruction target, from zero to one.
    pub const fn obstruction(&self) -> f32 {
        self.obstruction
    }

    /// Sets the obstruction target, clamped to zero to one.
    pub fn set_obstruction(&mut self, obstruction: f32) {
        self.obstruction = clamp(obstruction, 0.0, 1.0);
    }
}

/// The point sounds are heard from.
#[derive(Clone, Debug)]
pub struct AudioListener {
    /// Whether it hears anything.
    pub(super) enabled: bool,
    /// The linear gain.
    pub(super) gain: f32,
    /// The pose; the listener faces its negative z axis.
    pub(super) transform: Transform,
    /// The pose at the previous update.
    pub(super) previous_origin: Vec3,
    /// The velocity, as last derived or supplied.
    pub(super) velocity: Vec3,
    /// Whether the velocity was supplied for the next update.
    pub(super) velocity_supplied: bool,
    /// Whether there is a previous position.
    pub(super) has_previous: bool,
}

impl AudioListener {
    /// An enabled listener at the origin.
    pub(super) const fn new() -> Self {
        Self {
            enabled: true,
            gain: 1.0,
            transform: Transform::IDENTITY,
            previous_origin: Vec3::new(0.0, 0.0, 0.0),
            velocity: Vec3::new(0.0, 0.0, 0.0),
            velocity_supplied: false,
            has_previous: false,
        }
    }

    /// Whether the listener hears anything.
    pub const fn enabled(&self) -> bool {
        self.enabled
    }

    /// Enables or disables the listener.
    pub const fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    /// The linear gain.
    pub const fn gain(&self) -> f32 {
        self.gain
    }

    /// Sets the gain, floored at zero.
    pub fn set_gain(&mut self, gain: f32) {
        self.gain = max(gain, 0.0);
    }

    /// The pose.
    pub const fn transform(&self) -> &Transform {
        &self.transform
    }

    /// Sets the pose; the velocity is derived from the movement unless one is
    /// supplied.
    pub const fn set_transform(&mut self, transform: Transform) {
        self.transform = transform;
    }

    /// Sets the pose without deriving a velocity from the jump.
    pub const fn teleport(&mut self, transform: Transform) {
        self.transform = transform;
        self.previous_origin = transform.origin;
        self.velocity = Vec3::new(0.0, 0.0, 0.0);
        self.has_previous = false;
    }

    /// The velocity, in metres per second.
    pub const fn velocity(&self) -> Vec3 {
        self.velocity
    }

    /// Supplies the velocity for Doppler shift instead of deriving it.
    pub const fn set_velocity(&mut self, velocity: Vec3) {
        self.velocity = velocity;
        self.velocity_supplied = true;
    }

    /// The direction the listener faces.
    pub fn forward(&self) -> Vec3 {
        -self.transform.basis.z
    }

    /// The listener's up direction.
    pub const fn up(&self) -> Vec3 {
        self.transform.basis.y
    }

    /// The listener's right-hand direction.
    pub const fn right(&self) -> Vec3 {
        self.transform.basis.x
    }
}

/// The shape, priority and environment of a zone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ZoneSettings {
    /// Half the size of the box along each axis.
    pub half_extents: Vec3,
    /// The priority among overlapping zones.
    pub priority: i32,
    /// Whether the zone shuts out lower-priority zones.
    pub exclusive: bool,
    /// The width of the soft edge in metres.
    pub transition_distance: f32,
    /// The seconds a change of zone takes.
    pub transition_seconds: f32,
    /// The reverb and filtering inside the zone.
    pub environment: Environment,
    /// The ambience resource of the zone; invalid for none.
    pub ambience: Handle,
}

impl Default for ZoneSettings {
    /// A two metre cube with the default environment.
    fn default() -> Self {
        Self {
            half_extents: Vec3::new(1.0, 1.0, 1.0),
            priority: 0,
            exclusive: false,
            transition_distance: 1.0,
            transition_seconds: 0.35,
            environment: Environment::default(),
            ambience: Handle::default(),
        }
    }
}

impl ZoneSettings {
    /// The settings with every value brought into its valid range.
    pub fn clamped(mut self) -> Self {
        self.half_extents = Vec3::new(
            max(self.half_extents.x, 0.0),
            max(self.half_extents.y, 0.0),
            max(self.half_extents.z, 0.0),
        );
        self.transition_distance = max(self.transition_distance, 0.001);
        self.transition_seconds = max(self.transition_seconds, 0.0);
        self
    }
}

/// A box region that changes the audio environment.
#[derive(Clone, Debug)]
pub struct AudioZone {
    /// Whether the zone has any effect.
    pub(super) enabled: bool,
    /// The pose.
    pub(super) transform: Transform,
    /// The shape and environment.
    pub(super) settings: ZoneSettings,
}

impl AudioZone {
    /// An enabled zone at the origin.
    pub(super) fn new() -> Self {
        Self {
            enabled: true,
            transform: Transform::IDENTITY,
            settings: ZoneSettings::default().clamped(),
        }
    }

    /// Whether the zone has any effect.
    pub const fn enabled(&self) -> bool {
        self.enabled
    }

    /// Enables or disables the zone.
    pub const fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    /// The pose.
    pub const fn transform(&self) -> &Transform {
        &self.transform
    }

    /// Sets the pose.
    pub const fn set_transform(&mut self, transform: Transform) {
        self.transform = transform;
    }

    /// The shape and environment.
    pub const fn settings(&self) -> &ZoneSettings {
        &self.settings
    }

    /// Replaces the settings, bringing them into their valid ranges.
    pub fn set_settings(&mut self, settings: ZoneSettings) {
        self.settings = settings.clamped();
    }

    /// How strongly the zone applies at a point: zero outside, one deep inside,
    /// fading over the transition distance.
    pub fn weight_at(&self, position: Vec3) -> f32 {
        ZoneVolume {
            enabled: self.enabled,
            transform: self.transform,
            half_extents: self.settings.half_extents,
            transition_distance: self.settings.transition_distance,
        }
        .weight_at(position)
    }
}

/// A named mixing bus.
#[derive(Clone, Debug)]
pub struct AudioBus {
    /// The identifier derived from the name.
    pub(super) id: u32,
    /// The name.
    pub(super) name: String,
    /// The levels.
    pub(super) settings: BusSettings,
}

impl AudioBus {
    /// A bus with unity gain.
    pub(super) fn new(id: u32, name: String) -> Self {
        Self {
            id,
            name,
            settings: BusSettings::default(),
        }
    }

    /// The identifier.
    pub const fn id(&self) -> u32 {
        self.id
    }

    /// The name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The levels.
    pub const fn settings(&self) -> &BusSettings {
        &self.settings
    }

    /// The linear gain.
    pub const fn gain(&self) -> f32 {
        self.settings.gain
    }

    /// Sets the gain, floored at zero.
    pub fn set_gain(&mut self, gain: f32) {
        self.settings.gain = max(gain, 0.0);
    }

    /// Whether the bus is silent.
    pub const fn muted(&self) -> bool {
        self.settings.muted
    }

    /// Mutes or unmutes the bus.
    pub const fn set_muted(&mut self, muted: bool) {
        self.settings.muted = muted;
    }

    /// The low-pass cutoff, one being open.
    pub const fn low_pass(&self) -> f32 {
        self.settings.low_pass
    }

    /// Sets the low-pass cutoff, clamped to zero to one.
    pub fn set_low_pass(&mut self, cutoff: f32) {
        self.settings.low_pass = clamp(cutoff, 0.0, 1.0);
    }

    /// The reverb send level.
    pub const fn reverb_send(&self) -> f32 {
        self.settings.reverb_send
    }

    /// Sets the reverb send level, clamped to zero to one.
    pub fn set_reverb_send(&mut self, send: f32) {
        self.settings.reverb_send = clamp(send, 0.0, 1.0);
    }
}
