//! Audio on the stage: a world of sources, listeners and zones whose poses
//! follow their entities, the resources and clips the asset library supplies,
//! and the per-frame submission that reads those poses.
//!
//! The stage opens no device unless [`Stage::configure_audio`] is asked to, and
//! the editor never does: its sources exist as live objects but nothing
//! updates the world, so nothing sounds. A game calls
//! [`Stage::submit_scene_audio`] once a frame, after
//! [`Stage::resolve_transforms`] and before the render frame is built. The
//! submission never changes an entity.

use std::collections::HashMap;

use voxel_assets::{AssetLibrary, AssetStreamOpener};
use voxel_audio::Environment;
use voxel_audio::{
    Attenuation, AudioListener, AudioSource, AudioWorld, AudioZone, Cone, EntryShape,
    ObstructionQuery, ResourceShape, Rolloff, SourceSettings, StreamPolicy, ZoneSettings, bus_id,
    bus_names, resolved_stream_policy,
};
use voxel_audio_device::{AudioConfig, Output, create_world_with};
use voxel_document::{AssetReference, AudioPolicy, ComponentRecord, Guid, load_asset_meta};
use voxel_math::{Transform, Vec3};
use voxel_physics::collision::ray_cast;
use voxel_scene::ComponentKind;
use voxel_slot::Handle;

use crate::error::StageError;
use crate::props::{
    property_asset, property_bool, property_float, property_int, property_string, property_vec3,
};
use crate::stage::Stage;

/// The extension of a selection resource file.
const RESOURCE_EXTENSION: &str = ".audio";

/// A ray that reaches a surface before this fraction of its length is blocked,
/// so a ray ending on the surface the source sits on is not.
pub const OBSTRUCTION_FRACTION: f32 = 0.995;

/// What a frame's obstruction queries found.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SceneAudioStats {
    /// The queries answered.
    pub queries: usize,
    /// The queries whose line of sight was blocked.
    pub obstructed: usize,
}

/// The audio world of a stage, the device that plays it and the asset bindings
/// of what it loaded.
pub(crate) struct StageAudio {
    /// The device; dropped before the world it renders.
    output: Option<Output>,
    /// The world.
    world: AudioWorld,
    /// The clip registered for each audio file asset.
    clips: HashMap<Guid, Handle>,
    /// The resource registered for each audio asset.
    resources: HashMap<Guid, Handle>,
    /// Whether a source that asks to autoplay starts when it is applied.
    autoplay: bool,
}

impl Default for StageAudio {
    /// A silent world that needs no device.
    fn default() -> Self {
        let (output, world) =
            create_world_with(&AudioConfig::default(), Box::new(AssetStreamOpener));
        Self {
            output,
            world,
            clips: HashMap::new(),
            resources: HashMap::new(),
            autoplay: true,
        }
    }
}

/// The audio policy of a clip file as the stream policy the world takes.
const fn stream_policy(policy: AudioPolicy) -> StreamPolicy {
    match policy {
        AudioPolicy::Automatic => StreamPolicy::Automatic,
        AudioPolicy::Decompressed => StreamPolicy::Decompressed,
        AudioPolicy::Stream => StreamPolicy::Stream,
    }
}

/// The rolloff a record's attenuation key names.
fn rolloff_of(key: &str) -> Rolloff {
    match key {
        "linear" => Rolloff::Linear,
        "none" => Rolloff::None,
        _ => Rolloff::InverseDistance,
    }
}

/// The priority a record gives, clamped to what the world takes.
fn priority_of(record: &ComponentRecord) -> i32 {
    i32::try_from(property_int(record, "priority", 0)).unwrap_or(0)
}

impl Stage {
    /// Replaces the audio world with one built from the configuration. Opening
    /// a device is only done when the configuration asks for the device
    /// backend; when none can be opened the world is silent and
    /// [`AudioWorld::diagnostic`] says why.
    ///
    /// # Errors
    ///
    /// When sources, listeners or zones exist: they belong to the world.
    pub fn configure_audio(&mut self, config: &AudioConfig) -> Result<(), StageError> {
        let world = &self.audio.world;
        if !world.sources().is_empty() || !world.listeners().is_empty() || !world.zones().is_empty()
        {
            return Err(StageError::new(
                "the audio world cannot be reconfigured once it owns objects",
            ));
        }
        let (output, world) = create_world_with(config, Box::new(AssetStreamOpener));
        self.audio = StageAudio {
            output,
            world,
            clips: HashMap::new(),
            resources: HashMap::new(),
            autoplay: self.audio.autoplay,
        };
        Ok(())
    }

    /// The audio world.
    pub const fn audio(&self) -> &AudioWorld {
        &self.audio.world
    }

    /// The audio world, mutably: bus volumes, one-shots, mixes and the rest of
    /// what a game does with sound.
    pub const fn audio_mut(&mut self) -> &mut AudioWorld {
        &mut self.audio.world
    }

    /// Whether a device is playing the audio world.
    pub const fn audio_device_open(&self) -> bool {
        self.audio.output.is_some()
    }

    /// Whether a source that asks to autoplay starts when its component is
    /// applied. It is on by default; the editor turns it off.
    pub const fn audio_autoplay(&self) -> bool {
        self.audio.autoplay
    }

    /// Sets whether an autoplaying source starts when its component is applied.
    pub const fn set_audio_autoplay(&mut self, autoplay: bool) {
        self.audio.autoplay = autoplay;
    }

    /// The pose an entity's audio components start at.
    fn audio_pose(&mut self, entity: Handle) -> Transform {
        self.entity_global_transform(entity)
    }

    /// Creates an audio source on an entity.
    ///
    /// # Errors
    ///
    /// When the entity is not live or has one.
    pub fn create_audio_source(&mut self, entity: Handle) -> Result<Handle, StageError> {
        self.require_free(entity, ComponentKind::AudioSource, "an audio source")?;
        let pose = self.audio_pose(entity);
        let handle = self.audio.world.create_source();
        if let Some(source) = self.audio.world.source_mut(handle) {
            source.set_transform(pose);
        }
        self.register(entity, ComponentKind::AudioSource, handle);
        Ok(handle)
    }

    /// Creates an audio listener on an entity; the first one is the active one.
    ///
    /// # Errors
    ///
    /// When the entity is not live or has one.
    pub fn create_audio_listener(&mut self, entity: Handle) -> Result<Handle, StageError> {
        self.require_free(entity, ComponentKind::AudioListener, "an audio listener")?;
        let pose = self.audio_pose(entity);
        let handle = self.audio.world.create_listener();
        if let Some(listener) = self.audio.world.listener_mut(handle) {
            listener.set_transform(pose);
        }
        self.register(entity, ComponentKind::AudioListener, handle);
        Ok(handle)
    }

    /// Creates an audio zone on an entity.
    ///
    /// # Errors
    ///
    /// When the entity is not live or has one.
    pub fn create_audio_zone(&mut self, entity: Handle) -> Result<Handle, StageError> {
        self.require_free(entity, ComponentKind::AudioZone, "an audio zone")?;
        let pose = self.audio_pose(entity);
        let handle = self.audio.world.create_zone();
        if let Some(zone) = self.audio.world.zone_mut(handle) {
            zone.set_transform(pose);
        }
        self.register(entity, ComponentKind::AudioZone, handle);
        Ok(handle)
    }

    /// The handle of the audio source of an entity, in the audio world.
    pub fn find_audio_source(&self, entity: Handle) -> Option<Handle> {
        self.find(entity, ComponentKind::AudioSource)
    }

    /// The handle of the audio listener of an entity, in the audio world.
    pub fn find_audio_listener(&self, entity: Handle) -> Option<Handle> {
        self.find(entity, ComponentKind::AudioListener)
    }

    /// The handle of the audio zone of an entity, in the audio world.
    pub fn find_audio_zone(&self, entity: Handle) -> Option<Handle> {
        self.find(entity, ComponentKind::AudioZone)
    }

    /// The audio source of an entity.
    pub fn audio_source(&self, entity: Handle) -> Option<&AudioSource> {
        self.find_audio_source(entity)
            .and_then(|handle| self.audio.world.source(handle))
    }

    /// The audio source of an entity, mutably.
    pub fn audio_source_mut(&mut self, entity: Handle) -> Option<&mut AudioSource> {
        let handle = self.find_audio_source(entity)?;
        self.audio.world.source_mut(handle)
    }

    /// The audio listener of an entity.
    pub fn audio_listener(&self, entity: Handle) -> Option<&AudioListener> {
        self.find_audio_listener(entity)
            .and_then(|handle| self.audio.world.listener(handle))
    }

    /// The audio listener of an entity, mutably.
    pub fn audio_listener_mut(&mut self, entity: Handle) -> Option<&mut AudioListener> {
        let handle = self.find_audio_listener(entity)?;
        self.audio.world.listener_mut(handle)
    }

    /// The audio zone of an entity.
    pub fn audio_zone(&self, entity: Handle) -> Option<&AudioZone> {
        self.find_audio_zone(entity)
            .and_then(|handle| self.audio.world.zone(handle))
    }

    /// The audio zone of an entity, mutably.
    pub fn audio_zone_mut(&mut self, entity: Handle) -> Option<&mut AudioZone> {
        let handle = self.find_audio_zone(entity)?;
        self.audio.world.zone_mut(handle)
    }

    /// Destroys the audio object a component handle names.
    pub(crate) fn destroy_audio_object(&mut self, kind: ComponentKind, handle: Handle) {
        match kind {
            ComponentKind::AudioSource => self.audio.world.destroy_source(handle),
            ComponentKind::AudioListener => self.audio.world.destroy_listener(handle),
            ComponentKind::AudioZone => self.audio.world.destroy_zone(handle),
            _ => {}
        }
    }

    /// Writes the global transform of an entity to its audio objects.
    pub(crate) fn write_audio_pose(&mut self, entity: Handle, global: Transform) {
        if let Some(source) = self.audio_source_mut(entity) {
            source.set_transform(global);
        }
        if let Some(listener) = self.audio_listener_mut(entity) {
            listener.set_transform(global);
        }
        if let Some(zone) = self.audio_zone_mut(entity) {
            zone.set_transform(global);
        }
    }

    /// The clip the world holds for an audio file asset, loading and
    /// registering it on first use. Long clips stream, as the asset's
    /// `audio_policy` and length decide. The invalid handle for a reference
    /// with no asset.
    ///
    /// # Errors
    ///
    /// When the reference does not resolve or the file cannot be read.
    pub fn audio_clip_handle(
        &mut self,
        assets: &mut AssetLibrary,
        reference: &AssetReference,
    ) -> Result<Handle, StageError> {
        if !reference.asset.valid() {
            return Ok(Handle::default());
        }
        if let Some(&known) = self.audio.clips.get(&reference.asset)
            && self.audio.world.clip_exists(known)
        {
            return Ok(known);
        }
        let path = assets.resolve(reference)?;
        let info = assets.audio_clip_info(&path)?;
        let policy = load_asset_meta(&assets.root().join(&path))
            .ok()
            .flatten()
            .map_or(StreamPolicy::Automatic, |meta| {
                stream_policy(meta.audio_policy)
            });
        let loaded = if resolved_stream_policy(policy, &info) == StreamPolicy::Stream {
            self.audio
                .world
                .add_streaming_clip(&assets.root().join(&path))
                .map_err(|error| StageError::new(error.message()))?
        } else {
            let clip = assets.audio_clip(&path)?;
            self.audio.world.add_clip((*clip).clone())
        };
        self.audio.clips.insert(reference.asset, loaded);
        Ok(loaded)
    }

    /// The resource the world holds for an audio asset, loading and
    /// registering it on first use: a `.audio` selection resource over its
    /// clips, or one clip played as is. The invalid handle for a reference with
    /// no asset.
    ///
    /// # Errors
    ///
    /// When the reference does not resolve or a file cannot be loaded.
    pub fn audio_resource_handle(
        &mut self,
        assets: &mut AssetLibrary,
        reference: &AssetReference,
    ) -> Result<Handle, StageError> {
        if !reference.asset.valid() {
            return Ok(Handle::default());
        }
        if let Some(&known) = self.audio.resources.get(&reference.asset)
            && self.audio.world.has_resource(known)
        {
            return Ok(known);
        }
        let path = assets.resolve(reference)?;
        let created = if path.ends_with(RESOURCE_EXTENSION) {
            let asset = assets.audio_resource(&path)?;
            let mut clips = Vec::with_capacity(asset.entries.len());
            for entry in &asset.entries {
                clips.push(self.audio_clip_handle(assets, &entry.clip)?);
            }
            let shape = ResourceShape {
                mode: asset.mode,
                avoid_recent: asset.avoid_recent,
                gain: asset.gain,
                pitch: asset.pitch,
                entries: asset
                    .entries
                    .iter()
                    .map(|entry| EntryShape {
                        weight: entry.weight,
                        gain: entry.gain,
                    })
                    .collect(),
            };
            self.audio.world.add_resource(shape, &clips)
        } else {
            let clip = self.audio_clip_handle(assets, reference)?;
            self.audio.world.add_clip_resource(clip)
        };
        self.audio.resources.insert(reference.asset, created);
        Ok(created)
    }

    /// Answers the obstruction queries of the world with `blocked`, which is
    /// asked, for each, whether the line of sight from the listener to the
    /// source is blocked in this stage.
    fn resolve_obstruction(
        &mut self,
        mut blocked: impl FnMut(&mut Self, &ObstructionQuery) -> bool,
    ) -> SceneAudioStats {
        let mut stats = SceneAudioStats::default();
        if !self.audio.world.obstruction_settings().enabled {
            return stats;
        }
        let queries: Vec<ObstructionQuery> = self.audio.world.obstruction_queries().to_vec();
        for query in &queries {
            let answer = blocked(self, query);
            stats.queries += 1;
            if answer {
                stats.obstructed += 1;
            }
            self.audio
                .world
                .set_obstruction(query.source, if answer { 1.0 } else { 0.0 });
        }
        stats
    }

    /// Whether the scene's bodies block the line of sight of a query: a ray
    /// from the listener to the source that hits a shape before the source.
    fn line_of_sight_blocked(&mut self, query: &ObstructionQuery) -> bool {
        let ray = ray_cast::Query {
            origin: query.listener,
            translation: query.position - query.listener,
        };
        self.ray_cast(&ray)
            .is_some_and(|hit| hit.physics.fraction < OBSTRUCTION_FRACTION)
    }

    /// Submits the frame's audio: answers the obstruction queries of the last
    /// update with `blocked`, then updates the audio world from the poses the
    /// entities resolved to. Run it after [`Stage::resolve_transforms`] and
    /// before the render frame is built; it changes no entity.
    ///
    /// `blocked` is given the stage and a query, and says whether the line of
    /// sight from the listener to the source is blocked. It is the seam for a
    /// game that answers with its own geometry; [`Stage::submit_scene_audio`]
    /// answers with the stage's physics bodies.
    pub fn submit_scene_audio_with(
        &mut self,
        delta_seconds: f32,
        blocked: impl FnMut(&mut Self, &ObstructionQuery) -> bool,
    ) -> SceneAudioStats {
        let stats = self.resolve_obstruction(blocked);
        self.audio.world.update(delta_seconds);
        stats
    }

    /// Submits the frame's audio, casting each obstruction query as a ray
    /// against the stage's physics and voxel bodies. See
    /// [`Stage::submit_scene_audio_with`].
    pub fn submit_scene_audio(&mut self, delta_seconds: f32) -> SceneAudioStats {
        self.submit_scene_audio_with(delta_seconds, Self::line_of_sight_blocked)
    }

    /// Applies an audio source record to the source of an entity: its
    /// resource, routing and shaping, and whether it plays. A source that asks
    /// to autoplay starts when [`Stage::audio_autoplay`] allows.
    pub(crate) fn apply_audio_source(
        &mut self,
        assets: &mut AssetLibrary,
        entity: Handle,
        record: &ComponentRecord,
    ) -> Result<(), StageError> {
        let Some(handle) = self.find_audio_source(entity) else {
            return Ok(());
        };
        let reference = property_asset(record, "resource");
        let resource = self.audio_resource_handle(assets, &reference)?;
        let bus_name = property_string(record, "bus", "");
        let bus = bus_id(if bus_name.is_empty() {
            bus_names::EFFECTS.as_bytes()
        } else {
            bus_name.as_bytes()
        });
        let settings = SourceSettings {
            enabled: record.enabled,
            resource,
            bus,
            gain: property_float(record, "gain", 1.0),
            pitch: property_float(record, "pitch", 1.0),
            looping: property_bool(record, "loop", false),
            spatial: property_bool(record, "spatial", true),
            attenuation: Attenuation {
                rolloff: rolloff_of(&property_string(record, "attenuation", "inverse")),
                minimum_distance: property_float(record, "minimum_distance", 1.0),
                maximum_distance: property_float(record, "maximum_distance", 100.0),
            },
            cone: Cone {
                inner_degrees: property_float(record, "cone_inner_degrees", 360.0),
                outer_degrees: property_float(record, "cone_outer_degrees", 360.0),
                outer_gain: property_float(record, "cone_outer_gain", 0.0),
            },
            doppler: property_bool(record, "doppler", false),
            doppler_scale: property_float(record, "doppler_scale", 1.0),
            priority: priority_of(record),
            reverb_send: property_float(record, "reverb_send", 0.0),
            occlusion_enabled: property_bool(record, "occlusion", true),
        };
        if let Some(source) = self.audio.world.source_mut(handle) {
            source.set_settings(settings);
        }
        let wanted = self.audio.autoplay
            && property_bool(record, "autoplay", false)
            && record.enabled
            && resource.is_valid();
        self.audio.world.stop_source(handle);
        if wanted {
            self.audio.world.play(handle);
        }
        Ok(())
    }

    /// Applies an audio listener record to the listener of an entity; a
    /// listener that asks to be active becomes the one that is heard.
    pub(crate) fn apply_audio_listener(&mut self, entity: Handle, record: &ComponentRecord) {
        let Some(handle) = self.find_audio_listener(entity) else {
            return;
        };
        if let Some(listener) = self.audio.world.listener_mut(handle) {
            listener.set_enabled(record.enabled);
            listener.set_gain(property_float(record, "gain", 1.0));
        }
        if property_bool(record, "active", true) {
            let _ = self.audio.world.set_active_listener(handle);
        }
    }

    /// Applies an audio zone record to the zone of an entity.
    pub(crate) fn apply_audio_zone(
        &mut self,
        assets: &mut AssetLibrary,
        entity: Handle,
        record: &ComponentRecord,
    ) -> Result<(), StageError> {
        let Some(handle) = self.find_audio_zone(entity) else {
            return Ok(());
        };
        let ambience = property_asset(record, "ambience");
        let ambience = self.audio_resource_handle(assets, &ambience)?;
        let settings = ZoneSettings {
            half_extents: property_vec3(record, "half_extents", Vec3::new(2.0, 2.0, 2.0)),
            priority: priority_of(record),
            exclusive: property_bool(record, "exclusive", false),
            transition_distance: property_float(record, "transition_distance", 1.0),
            transition_seconds: property_float(record, "transition_seconds", 0.35),
            environment: Environment {
                reverb_send: property_float(record, "reverb_send", 0.0),
                reverb_decay_seconds: property_float(record, "reverb_decay", 1.2),
                reverb_damping: property_float(record, "reverb_damping", 0.5),
                high_frequency_damping: property_float(record, "high_frequency_damping", 0.0),
                ambient_gain: property_float(record, "ambient_gain", 1.0),
            },
            ambience,
        };
        if let Some(zone) = self.audio.world.zone_mut(handle) {
            zone.set_enabled(record.enabled);
            zone.set_settings(settings);
        }
        Ok(())
    }
}
