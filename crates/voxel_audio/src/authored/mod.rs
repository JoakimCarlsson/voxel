//! The authored side of an audio world: sources, listeners, zones and buses
//! that a game or a scene creates and moves, and the per-frame snapshot of
//! them that drives the [`World`].
//!
//! The authored objects know no scene, entity or document. A scene gives them
//! poses and settings; [`AudioWorld::update`] hands them to the world and keeps
//! the velocities and smoothed obstruction it derives.

mod objects;

use std::path::Path;

use crate::clip::{Clip, ClipInfo};
use crate::error::Error;
use crate::handle::{Handle, SlotMap};
use crate::mix::Mix;
use crate::selector::ResourceShape;
use crate::units::bus_id;
use crate::world::{
    BUS_CAPACITY, Backend, BusInput, ListenerInput, ObstructionQuery, ObstructionSettings, OneShot,
    PlaybackStatus, SourceInput, SourcePlay, Stats, StreamOpener, UpdateInput, World, WorldConfig,
    ZoneInput,
};
use crate::zone::Environment;

pub use objects::{
    AudioBus, AudioListener, AudioSource, AudioZone, SourceSettings, ZoneSettings, bus_names,
};

/// Owns clips, resources, buses, sources, listeners and zones, and mixes them.
pub struct AudioWorld {
    /// The world that mixes.
    world: World,
    /// The backend that is in use, which may differ from the one asked for.
    backend: Backend,
    /// Why a requested backend was not used; empty when it was.
    diagnostic: String,
    /// The sources.
    sources: SlotMap<AudioSource>,
    /// The listeners.
    listeners: SlotMap<AudioListener>,
    /// The zones.
    zones: SlotMap<AudioZone>,
    /// The buses in creation order.
    buses: Vec<AudioBus>,
    /// The identifiers of the buses in creation order.
    bus_ids: Vec<u32>,
    /// The identifier of the master bus.
    master: u32,
    /// The listener that hears.
    active: Handle,
    /// Whether a bus changed since the last update.
    buses_dirty: bool,
    /// The environment outside every zone.
    default_environment: Environment,
    /// How obstruction is scheduled and applied.
    obstruction: ObstructionSettings,
}

impl AudioWorld {
    /// Creates a world with the configuration and the builtin buses. The
    /// backend is not opened: for [`Backend::Device`] the caller pulls the
    /// mixer from its own thread.
    pub fn new(config: WorldConfig, opener: Box<dyn StreamOpener>) -> Self {
        let mut created = Self {
            backend: config.backend,
            world: World::new(config, opener),
            diagnostic: String::new(),
            sources: SlotMap::default(),
            listeners: SlotMap::default(),
            zones: SlotMap::default(),
            buses: Vec::new(),
            bus_ids: Vec::new(),
            master: bus_id(bus_names::MASTER.as_bytes()),
            active: Handle::default(),
            buses_dirty: true,
            default_environment: Environment::default(),
            obstruction: ObstructionSettings::default(),
        };
        for name in bus_names::BUILTIN {
            created.push_bus(name);
        }
        created
    }

    /// Adds a bus unless one with the same identifier exists; the identifier is
    /// returned, or zero when the buses are full.
    fn push_bus(&mut self, name: &str) -> u32 {
        let id = bus_id(name.as_bytes());
        if self.buses.iter().any(|bus| bus.id == id) {
            return id;
        }
        if self.buses.len() >= BUS_CAPACITY as usize {
            return 0;
        }
        self.buses.push(objects::AudioBus::new(id, name.to_owned()));
        self.bus_ids.push(id);
        self.buses_dirty = true;
        id
    }

    /// The mixer world, for the thread that renders and for what the facade
    /// does not wrap.
    pub const fn world(&self) -> &World {
        &self.world
    }

    /// The mixer world, mutably.
    pub const fn world_mut(&mut self) -> &mut World {
        &mut self.world
    }

    /// The normalised configuration.
    pub fn config(&self) -> &WorldConfig {
        self.world.config()
    }

    /// The backend in use.
    pub const fn backend(&self) -> Backend {
        self.backend
    }

    /// Records why a requested backend was not used.
    pub fn set_diagnostic(&mut self, diagnostic: String) {
        self.diagnostic = diagnostic;
    }

    /// Why a requested backend was not used; empty when it was.
    pub fn diagnostic(&self) -> &str {
        &self.diagnostic
    }

    /// The mixing sample rate.
    pub fn sample_rate(&self) -> u32 {
        self.world.config().sample_rate
    }

    /// Frames mixed so far.
    pub fn clock(&self) -> i64 {
        self.world.clock()
    }

    /// The counters of the latest update.
    pub fn stats(&self) -> Stats {
        self.world.stats()
    }

    /// Registers a decoded clip.
    pub fn add_clip(&mut self, clip: Clip) -> Handle {
        self.world.add_clip(clip)
    }

    /// Registers a clip streamed from a file.
    ///
    /// # Errors
    ///
    /// When the file cannot be opened for streaming.
    pub fn add_streaming_clip(&mut self, path: &Path) -> Result<Handle, Error> {
        self.world.add_streaming_clip(path)
    }

    /// Whether a clip streams.
    pub fn clip_streams(&self, clip: Handle) -> bool {
        self.world.clip_streams(clip)
    }

    /// Whether a clip handle is live.
    pub fn has_clip(&self, clip: Handle) -> bool {
        self.world.has_clip(clip)
    }

    /// Whether a clip exists, even one destroyed that is still playing.
    pub fn clip_exists(&self, clip: Handle) -> bool {
        self.world.clip_exists(clip)
    }

    /// The shape of a clip.
    pub fn clip_info(&self, clip: Handle) -> Option<ClipInfo> {
        self.world.clip_info(clip)
    }

    /// Destroys a clip once nothing plays it.
    pub fn destroy_clip(&mut self, clip: Handle) {
        self.world.destroy_clip(clip);
    }

    /// The live clips.
    pub fn clips(&self) -> &[Handle] {
        self.world.clip_handles()
    }

    /// Registers a selection resource over registered clips, one per entry.
    pub fn add_resource(&mut self, shape: ResourceShape, clips: &[Handle]) -> Handle {
        self.world.add_resource(shape, clips)
    }

    /// Registers a resource that plays one clip.
    pub fn add_clip_resource(&mut self, clip: Handle) -> Handle {
        self.world.add_clip_resource(clip)
    }

    /// Whether a resource handle is live.
    pub fn has_resource(&self, resource: Handle) -> bool {
        self.world.has_resource(resource)
    }

    /// Destroys a resource.
    pub fn destroy_resource(&mut self, resource: Handle) {
        self.world.destroy_resource(resource);
    }

    /// The live resources.
    pub fn resources(&self) -> &[Handle] {
        self.world.resource_handles()
    }

    /// The clip a resource plays first.
    pub fn resource_clip(&self, resource: Handle) -> Handle {
        self.world.resource_clip(resource)
    }

    /// Creates a bus, or finds the one with the same name.
    ///
    /// # Errors
    ///
    /// When the world has no bus left.
    pub fn create_bus(&mut self, name: &str) -> Result<u32, Error> {
        match self.push_bus(name) {
            0 => Err(Error::new("the audio world is out of mix buses")),
            id => Ok(id),
        }
    }

    /// The identifier of the bus with a name; zero when there is none.
    pub fn find_bus(&self, name: &str) -> u32 {
        let id = bus_id(name.as_bytes());
        if self.has_bus(id) { id } else { 0 }
    }

    /// Whether a bus exists.
    pub fn has_bus(&self, id: u32) -> bool {
        self.buses.iter().any(|bus| bus.id == id)
    }

    /// A bus.
    pub fn bus(&self, id: u32) -> Option<&AudioBus> {
        self.buses.iter().find(|bus| bus.id == id)
    }

    /// A bus for modification; the buses are sent to the mixer at the next
    /// update.
    pub fn bus_mut(&mut self, id: u32) -> Option<&mut AudioBus> {
        self.buses_dirty = true;
        self.buses.iter_mut().find(|bus| bus.id == id)
    }

    /// The identifiers of every bus in creation order.
    pub fn buses(&self) -> &[u32] {
        &self.bus_ids
    }

    /// The identifier of the master bus.
    pub const fn master_bus(&self) -> u32 {
        self.master
    }

    /// Creates a source on the effects bus, or the master bus without one.
    pub fn create_source(&mut self) -> Handle {
        let effects = self.find_bus(bus_names::EFFECTS);
        let bus = if effects == 0 { self.master } else { effects };
        self.sources.insert(AudioSource::new(SourceSettings {
            bus,
            ..SourceSettings::default()
        }))
    }

    /// Whether a source handle is live.
    pub fn has_source(&self, source: Handle) -> bool {
        self.sources.contains(source)
    }

    /// A source.
    pub fn source(&self, source: Handle) -> Option<&AudioSource> {
        self.sources.get(source)
    }

    /// A source for modification.
    pub fn source_mut(&mut self, source: Handle) -> Option<&mut AudioSource> {
        self.sources.get_mut(source)
    }

    /// Destroys a source and stops its playbacks.
    pub fn destroy_source(&mut self, source: Handle) {
        if self.sources.contains(source) {
            self.world.stop_source(source);
            self.sources.remove(source);
        }
    }

    /// The live sources.
    pub fn sources(&self) -> &[Handle] {
        self.sources.handles()
    }

    /// Creates a listener; the first one created is the active one.
    pub fn create_listener(&mut self) -> Handle {
        let handle = self.listeners.insert(AudioListener::new());
        if !self.active.is_valid() {
            self.active = handle;
        }
        handle
    }

    /// Whether a listener handle is live.
    pub fn has_listener(&self, listener: Handle) -> bool {
        self.listeners.contains(listener)
    }

    /// A listener.
    pub fn listener(&self, listener: Handle) -> Option<&AudioListener> {
        self.listeners.get(listener)
    }

    /// A listener for modification.
    pub fn listener_mut(&mut self, listener: Handle) -> Option<&mut AudioListener> {
        self.listeners.get_mut(listener)
    }

    /// Destroys a listener; the first remaining one becomes the active one
    /// when it was.
    pub fn destroy_listener(&mut self, listener: Handle) {
        if self.listeners.remove(listener).is_none() {
            return;
        }
        if self.active == listener {
            self.active = self
                .listeners
                .handles()
                .first()
                .copied()
                .unwrap_or_default();
        }
    }

    /// The live listeners.
    pub fn listeners(&self) -> &[Handle] {
        self.listeners.handles()
    }

    /// Chooses the listener that is heard; the invalid handle chooses none.
    ///
    /// # Errors
    ///
    /// When the handle is valid but names no listener.
    pub fn set_active_listener(&mut self, listener: Handle) -> Result<(), Error> {
        if listener.is_valid() && !self.listeners.contains(listener) {
            return Err(Error::new("no audio listener for this handle"));
        }
        self.active = listener;
        Ok(())
    }

    /// The listener that is heard.
    pub const fn active_listener(&self) -> Handle {
        self.active
    }

    /// The listener used for mixing, when there is a usable one.
    pub fn find_active_listener(&self) -> Option<&AudioListener> {
        self.listeners.get(self.active)
    }

    /// Creates a zone.
    pub fn create_zone(&mut self) -> Handle {
        self.zones.insert(AudioZone::new())
    }

    /// Whether a zone handle is live.
    pub fn has_zone(&self, zone: Handle) -> bool {
        self.zones.contains(zone)
    }

    /// A zone.
    pub fn zone(&self, zone: Handle) -> Option<&AudioZone> {
        self.zones.get(zone)
    }

    /// A zone for modification.
    pub fn zone_mut(&mut self, zone: Handle) -> Option<&mut AudioZone> {
        self.zones.get_mut(zone)
    }

    /// Destroys a zone.
    pub fn destroy_zone(&mut self, zone: Handle) {
        self.zones.remove(zone);
    }

    /// The live zones.
    pub fn zones(&self) -> &[Handle] {
        self.zones.handles()
    }

    /// Sets the environment used outside every zone.
    pub const fn set_default_environment(&mut self, environment: Environment) {
        self.default_environment = environment;
    }

    /// The environment used outside every zone.
    pub const fn default_environment(&self) -> &Environment {
        &self.default_environment
    }

    /// The environment applied at the listener now.
    pub fn environment(&self) -> &Environment {
        self.world.environment()
    }

    /// Snaps the applied environment to the default.
    pub fn reset_environment(&mut self) {
        self.world.reset_environment(self.default_environment);
        self.buses_dirty = true;
    }

    /// The obstruction settings.
    pub const fn obstruction_settings(&self) -> &ObstructionSettings {
        &self.obstruction
    }

    /// The obstruction settings, mutably.
    pub const fn obstruction_settings_mut(&mut self) -> &mut ObstructionSettings {
        &mut self.obstruction
    }

    /// The obstruction queries the world wants answered.
    pub fn obstruction_queries(&self) -> &[ObstructionQuery] {
        self.world.obstruction_queries()
    }

    /// Supplies the result of an obstruction query.
    pub fn set_obstruction(&mut self, source: Handle, obstruction: f32) {
        if let Some(found) = self.sources.get_mut(source) {
            found.set_obstruction(obstruction);
        }
    }

    /// Starts a source; the invalid handle when the source is missing,
    /// disabled or has nothing to play.
    pub fn play(&mut self, source: Handle) -> Handle {
        self.play_scheduled(source, 0)
    }

    /// Starts a source on a clock frame.
    pub fn play_scheduled(&mut self, source: Handle, start: i64) -> Handle {
        let Some(found) = self.sources.get(source) else {
            return Handle::default();
        };
        if !found.settings.enabled {
            return Handle::default();
        }
        let settings = found.settings;
        let play = SourcePlay {
            source,
            resource: settings.resource,
            bus: settings.bus,
            looping: settings.looping,
            spatial: settings.spatial,
            doppler: settings.doppler,
            doppler_scale: settings.doppler_scale,
            gain: settings.gain,
            pitch: settings.pitch,
            priority: settings.priority,
            reverb_send: settings.reverb_send,
            attenuation: settings.attenuation,
            cone: settings.cone,
            transform: found.transform,
        };
        self.world.play_source(&play, start)
    }

    /// Plays a fire-and-forget sound.
    pub fn play_one_shot(&mut self, shot: &OneShot) -> Handle {
        self.world.play_one_shot(shot)
    }

    /// Pauses a playback.
    pub fn pause(&mut self, playback: Handle) {
        self.world.pause(playback);
    }

    /// Resumes a paused playback.
    pub fn resume(&mut self, playback: Handle) {
        self.world.resume(playback);
    }

    /// Stops a playback.
    pub fn stop(&mut self, playback: Handle) {
        self.world.stop(playback);
    }

    /// Stops every playback of a source.
    pub fn stop_source(&mut self, source: Handle) {
        self.world.stop_source(source);
    }

    /// Stops every playback.
    pub fn stop_all(&mut self) {
        self.world.stop_all();
    }

    /// The state of a playback.
    pub fn status(&self, playback: Handle) -> PlaybackStatus {
        self.world.status(playback)
    }

    /// The live playbacks.
    pub fn playbacks(&self) -> &[Handle] {
        self.world.playback_handles()
    }

    /// The playbacks that finished in the last update.
    pub fn finished(&self) -> &[Handle] {
        self.world.finished_handles()
    }

    /// Blends toward a mix over `seconds`; instantly when it is zero.
    pub fn set_mix(&mut self, mix: Mix, seconds: f32) {
        self.world.set_mix(mix, seconds);
    }

    /// Blends the current mix back to rest.
    pub fn clear_mix(&mut self, seconds: f32) {
        self.world.clear_mix(seconds);
    }

    /// The mix applied now.
    pub fn mix(&self) -> &Mix {
        self.world.mix()
    }

    /// The mix being blended toward.
    pub fn target_mix(&self) -> &Mix {
        self.world.target_mix()
    }

    /// Whether a mix blend is running.
    pub fn mixing(&self) -> bool {
        self.world.mixing()
    }

    /// Sets the master gain.
    pub fn set_master_gain(&mut self, gain: f32) {
        self.world.set_master_gain(gain);
    }

    /// The master gain.
    pub fn master_gain(&self) -> f32 {
        self.world.master_gain()
    }

    /// Suspends or resumes mixing.
    pub fn set_suspended(&mut self, suspended: bool) {
        self.world.set_suspended(suspended);
    }

    /// Whether mixing is suspended.
    pub fn suspended(&self) -> bool {
        self.world.suspended()
    }

    /// Snapshots every source, listener, zone and bus, advances the world by
    /// `delta_seconds` and keeps the velocities and smoothed obstruction it
    /// derived.
    pub fn update(&mut self, delta_seconds: f32) {
        let sources: Vec<SourceInput> = self
            .sources
            .handles()
            .iter()
            .filter_map(|&handle| self.sources.get(handle).map(|s| source_input(handle, s)))
            .collect();
        let listeners: Vec<ListenerInput> = self
            .listeners
            .handles()
            .iter()
            .filter_map(|&handle| {
                self.listeners
                    .get(handle)
                    .map(|listener| listener_input(handle, listener))
            })
            .collect();
        let zones: Vec<ZoneInput> = self
            .zones
            .handles()
            .iter()
            .filter_map(|&handle| self.zones.get(handle).map(|zone| zone_input(handle, zone)))
            .collect();
        let buses: Vec<BusInput> = self
            .buses
            .iter()
            .map(|bus| BusInput {
                id: bus.id,
                settings: bus.settings,
            })
            .collect();
        let output = self.world.update(&UpdateInput {
            delta: delta_seconds,
            sources: &sources,
            listeners: &listeners,
            active_listener: self.active,
            zones: &zones,
            buses: &buses,
            default_environment: self.default_environment,
            obstruction: self.obstruction,
            buses_dirty: self.buses_dirty,
        });
        self.buses_dirty = false;
        let source_handles: Vec<Handle> = self.sources.handles().to_vec();
        for (handle, derived) in source_handles.into_iter().zip(&output.sources) {
            if let Some(source) = self.sources.get_mut(handle) {
                source.velocity = derived.velocity;
                source.smoothed_obstruction = derived.smoothed_obstruction;
                source.previous_origin = source.transform.origin;
                source.has_previous = true;
                source.velocity_supplied = false;
            }
        }
        let listener_handles: Vec<Handle> = self.listeners.handles().to_vec();
        for (handle, derived) in listener_handles.into_iter().zip(&output.listeners) {
            if let Some(listener) = self.listeners.get_mut(handle) {
                listener.velocity = derived.velocity;
                listener.previous_origin = listener.transform.origin;
                listener.has_previous = true;
                listener.velocity_supplied = false;
            }
        }
    }

    /// Mixes interleaved stereo into a buffer and returns the frames written.
    pub fn render(&mut self, output: &mut [f32]) -> usize {
        self.world.render(output)
    }
}

/// The snapshot of a source for an update.
fn source_input(handle: Handle, source: &AudioSource) -> SourceInput {
    let settings = &source.settings;
    SourceInput {
        handle,
        enabled: settings.enabled,
        looping: settings.looping,
        spatial: settings.spatial,
        doppler: settings.doppler,
        occlusion_enabled: settings.occlusion_enabled,
        bus: settings.bus,
        priority: settings.priority,
        attenuation: settings.attenuation,
        cone: settings.cone,
        doppler_scale: settings.doppler_scale,
        transform: source.transform,
        previous_origin: source.previous_origin,
        velocity: source.velocity,
        velocity_supplied: source.velocity_supplied,
        has_previous: source.has_previous,
        obstruction: source.obstruction,
        smoothed_obstruction: source.smoothed_obstruction,
    }
}

/// The snapshot of a listener for an update.
const fn listener_input(handle: Handle, listener: &AudioListener) -> ListenerInput {
    ListenerInput {
        handle,
        enabled: listener.enabled,
        gain: listener.gain,
        transform: listener.transform,
        previous_origin: listener.previous_origin,
        velocity: listener.velocity,
        velocity_supplied: listener.velocity_supplied,
        has_previous: listener.has_previous,
    }
}

/// The snapshot of a zone for an update.
fn zone_input(handle: Handle, zone: &AudioZone) -> ZoneInput {
    let settings = &zone.settings;
    ZoneInput {
        handle,
        volume: crate::zone::ZoneVolume {
            enabled: zone.enabled,
            transform: zone.transform,
            half_extents: settings.half_extents,
            transition_distance: settings.transition_distance,
        },
        priority: settings.priority,
        exclusive: settings.exclusive,
        environment: settings.environment,
        transition_seconds: settings.transition_seconds,
    }
}
