//! The snapshots the caller gives the world and the results it gets back.

use voxel_math::{Transform, Vec3};

use crate::handle::Handle;
use crate::mixer::BusSettings;
use crate::spatial::{Attenuation, Cone};
use crate::zone::{Environment, ZoneVolume};

/// A source as the caller has authored it, with the bookkeeping the world
/// needs to derive its velocity and smooth its obstruction.
#[derive(Clone, Copy, Debug)]
pub struct SourceInput {
    /// The source's handle.
    pub handle: Handle,
    /// Whether the source can be heard.
    pub enabled: bool,
    /// Whether playbacks wrap.
    pub looping: bool,
    /// Whether the source is positioned in the world.
    pub spatial: bool,
    /// Whether Doppler shifts its pitch.
    pub doppler: bool,
    /// Whether obstruction applies to it.
    pub occlusion_enabled: bool,
    /// The bus identifier, or zero for the master bus.
    pub bus: u32,
    /// The priority when voices are scarce.
    pub priority: i32,
    /// The distance model.
    pub attenuation: Attenuation,
    /// The directional cone.
    pub cone: Cone,
    /// The Doppler exaggeration.
    pub doppler_scale: f32,
    /// The pose.
    pub transform: Transform,
    /// The position at the previous update.
    pub previous_origin: Vec3,
    /// The velocity, as last derived or supplied.
    pub velocity: Vec3,
    /// Whether the caller supplied the velocity this frame.
    pub velocity_supplied: bool,
    /// Whether there is a previous position.
    pub has_previous: bool,
    /// The obstruction the caller measured.
    pub obstruction: f32,
    /// The obstruction as smoothed so far.
    pub smoothed_obstruction: f32,
}

/// What the update derived for a source.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SourceOutput {
    /// The velocity to keep.
    pub velocity: Vec3,
    /// The smoothed obstruction to keep.
    pub smoothed_obstruction: f32,
}

/// A listener as the caller has authored it.
#[derive(Clone, Copy, Debug)]
pub struct ListenerInput {
    /// The listener's handle.
    pub handle: Handle,
    /// Whether the listener hears anything.
    pub enabled: bool,
    /// The listener's gain.
    pub gain: f32,
    /// The pose; the listener faces its negative z axis.
    pub transform: Transform,
    /// The position at the previous update.
    pub previous_origin: Vec3,
    /// The velocity, as last derived or supplied.
    pub velocity: Vec3,
    /// Whether the caller supplied the velocity this frame.
    pub velocity_supplied: bool,
    /// Whether there is a previous position.
    pub has_previous: bool,
}

/// What the update derived for a listener.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ListenerOutput {
    /// The velocity to keep.
    pub velocity: Vec3,
}

/// A zone as the caller has authored it.
#[derive(Clone, Copy, Debug)]
pub struct ZoneInput {
    /// The zone's handle.
    pub handle: Handle,
    /// The box and its edge.
    pub volume: ZoneVolume,
    /// The zone's priority.
    pub priority: i32,
    /// Whether the zone shuts out lower-priority zones.
    pub exclusive: bool,
    /// The environment inside the zone.
    pub environment: Environment,
    /// How long entering the zone takes to settle, in seconds.
    pub transition_seconds: f32,
}

/// A bus as the caller has authored it.
#[derive(Clone, Copy, Debug)]
pub struct BusInput {
    /// The bus identifier.
    pub id: u32,
    /// The bus settings.
    pub settings: BusSettings,
}

/// How obstruction queries are scheduled and applied.
#[derive(Clone, Copy, Debug)]
pub struct ObstructionSettings {
    /// Whether obstruction is evaluated.
    pub enabled: bool,
    /// How many sources are tested per update.
    pub queries_per_frame: u32,
    /// Sources farther than this are not tested.
    pub maximum_distance: f32,
    /// How long obstruction takes to build up, in seconds.
    pub attack_seconds: f32,
    /// How long it takes to clear, in seconds.
    pub release_seconds: f32,
    /// The gain of a fully obstructed direct path.
    pub direct_gain: f32,
    /// The cutoff of a fully obstructed direct path.
    pub low_pass: f32,
}

/// A line of sight the caller should test.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ObstructionQuery {
    /// The source.
    pub source: Handle,
    /// The listener position.
    pub listener: Vec3,
    /// The source position.
    pub position: Vec3,
}

/// Everything the world reads of the caller's state for one update.
pub struct UpdateInput<'a> {
    /// Seconds since the last update.
    pub delta: f32,
    /// Every source.
    pub sources: &'a [SourceInput],
    /// Every listener.
    pub listeners: &'a [ListenerInput],
    /// The listener that hears.
    pub active_listener: Handle,
    /// Every zone.
    pub zones: &'a [ZoneInput],
    /// Every bus, in mixer order.
    pub buses: &'a [BusInput],
    /// The environment outside every zone.
    pub default_environment: Environment,
    /// The obstruction settings.
    pub obstruction: ObstructionSettings,
    /// Whether the caller changed a bus since the last update.
    pub buses_dirty: bool,
}

/// What the update derived for each source and listener, in input order.
#[derive(Clone, Debug, Default)]
pub struct UpdateOutput {
    /// One entry per source.
    pub sources: Vec<SourceOutput>,
    /// One entry per listener.
    pub listeners: Vec<ListenerOutput>,
}

/// The source properties a playback copies when it starts.
#[derive(Clone, Copy, Debug)]
pub struct SourcePlay {
    /// The source.
    pub source: Handle,
    /// The resource it plays.
    pub resource: Handle,
    /// The bus identifier, or zero for the master bus.
    pub bus: u32,
    /// Whether the playback wraps.
    pub looping: bool,
    /// Whether it is positioned in the world.
    pub spatial: bool,
    /// Whether Doppler shifts its pitch.
    pub doppler: bool,
    /// The Doppler exaggeration.
    pub doppler_scale: f32,
    /// The source gain.
    pub gain: f32,
    /// The source pitch.
    pub pitch: f32,
    /// The priority.
    pub priority: i32,
    /// The reverb send.
    pub reverb_send: f32,
    /// The distance model.
    pub attenuation: Attenuation,
    /// The directional cone.
    pub cone: Cone,
    /// The pose.
    pub transform: Transform,
}

/// A fire-and-forget sound.
#[derive(Clone, Copy, Debug)]
pub struct OneShot {
    /// The resource to play.
    pub resource: Handle,
    /// Where it sounds.
    pub position: Vec3,
    /// How it moves.
    pub velocity: Vec3,
    /// Whether it is positioned in the world.
    pub spatial: bool,
    /// The bus identifier, or zero for the master bus.
    pub bus: u32,
    /// The gain.
    pub gain: f32,
    /// The pitch.
    pub pitch: f32,
    /// The priority.
    pub priority: i32,
    /// The reverb send.
    pub reverb_send: f32,
    /// The distance model.
    pub attenuation: Attenuation,
}

impl OneShot {
    /// A spatial one-shot of a resource at the origin: unity gain and pitch,
    /// the master bus and the default distance model.
    pub fn new(resource: Handle) -> Self {
        Self {
            resource,
            position: Vec3::default(),
            velocity: Vec3::default(),
            spatial: true,
            bus: 0,
            gain: 1.0,
            pitch: 1.0,
            priority: 0,
            reverb_send: 0.0,
            attenuation: Attenuation::default(),
        }
    }
}

impl Default for ObstructionSettings {
    /// Enabled, eight queries a frame out to sixty metres.
    fn default() -> Self {
        Self {
            enabled: true,
            queries_per_frame: 8,
            maximum_distance: 60.0,
            attack_seconds: 0.12,
            release_seconds: 0.35,
            direct_gain: 0.35,
            low_pass: 0.25,
        }
    }
}
