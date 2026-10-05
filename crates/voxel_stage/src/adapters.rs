//! The component adapters of the built-in component types: how a component
//! record becomes a component of the stage, is updated in place, is removed,
//! and how large it is.

use voxel_assets::AssetLibrary;
use voxel_authoring::registry::Registry;
use voxel_document::builtin_schema as keys;
use voxel_document::{AssetReference, ComponentRecord, ComponentSource, EntityRecord};
use voxel_grid::Grid;
use voxel_math::projection::ClipRange;
use voxel_math::{Aabb, Vec3};
use voxel_render::frame::{Color, LightKind};
use voxel_scene::{BodyKind, ComponentKind};
use voxel_slot::Handle;

use crate::error::StageError;
use crate::particles::effect_handle;
use crate::props::{
    property_asset, property_bool, property_color, property_float, property_int, property_of,
    property_string, property_vec3,
};
use crate::records::{
    AnimationPlayerRecord, AudioListenerRecord, AudioSourceRecord, AudioZoneRecord, PlayerClip,
    VoxelBodyConfig,
};
use crate::stage::{Stage, tagged};

/// What an adapter needs besides the stage.
pub struct Context<'a> {
    /// The library assets are loaded from.
    pub assets: &'a mut AssetLibrary,
    /// The registry component types are looked up in.
    pub registry: &'a Registry,
}

/// The component an adapter realizes.
#[derive(Clone, Copy)]
pub struct Target<'a> {
    /// The entity of the stage that receives the component.
    pub entity: Handle,
    /// The record of the entity that owns the component.
    pub owner: &'a EntityRecord,
    /// The component record.
    pub record: &'a ComponentRecord,
}

/// Turns the records of one component type into components of the stage.
pub trait ComponentAdapter {
    /// Creates the component and applies the record to it.
    ///
    /// # Errors
    ///
    /// A description when the component cannot be made.
    fn create(
        &self,
        stage: &mut Stage,
        context: &mut Context<'_>,
        target: Target<'_>,
    ) -> Result<(), StageError>;

    /// Applies the record to the component the entity already has, without
    /// rebuilding it.
    ///
    /// # Errors
    ///
    /// A description when the record cannot be applied.
    fn apply(
        &self,
        stage: &mut Stage,
        context: &mut Context<'_>,
        target: Target<'_>,
    ) -> Result<(), StageError>;

    /// Removes the component of the entity.
    fn remove(&self, stage: &mut Stage, entity: Handle);

    /// The box the component occupies in the entity's space, when it has a
    /// size.
    fn local_bounds(&self, _assets: &mut AssetLibrary, _record: &ComponentRecord) -> Option<Aabb> {
        None
    }
}

/// The adapter of a component type, when the type has one; types without an
/// adapter are implemented by behaviours.
pub fn adapter_for(registry: &Registry, key: &str) -> Option<Box<dyn ComponentAdapter>> {
    let adapter: Box<dyn ComponentAdapter> = match key {
        keys::VOXEL_MODEL => Box::new(VoxelModelAdapter),
        keys::VOXEL_BODY => Box::new(VoxelBodyAdapter),
        keys::CAMERA => Box::new(CameraAdapter),
        keys::DIRECTIONAL_LIGHT => Box::new(LightAdapter(LightKind::Directional)),
        keys::POINT_LIGHT => Box::new(LightAdapter(LightKind::Point)),
        keys::SPOT_LIGHT => Box::new(LightAdapter(LightKind::Spot)),
        keys::AUDIO_SOURCE => Box::new(AudioSourceAdapter),
        keys::AUDIO_LISTENER => Box::new(AudioListenerAdapter),
        keys::AUDIO_ZONE => Box::new(AudioZoneAdapter),
        keys::ANIMATION_PLAYER => Box::new(AnimationPlayerAdapter),
        keys::PARTICLE_EMITTER => Box::new(ParticleEmitterAdapter),
        _ => {
            let schema = registry.find(key)?;
            if schema.source == ComponentSource::Engine && registry.is_ui_component(key) {
                Box::new(UiAdapter(key.to_owned()))
            } else {
                return None;
            }
        }
    };
    Some(adapter)
}

/// Converts an authored colour.
const fn frame_color(value: voxel_document::Color) -> Color {
    Color::new(value.r, value.g, value.b)
}

/// Finds the object of a voxel model a record selects: the named one, or the
/// first.
fn resolve_object(
    assets: &mut AssetLibrary,
    record: &ComponentRecord,
) -> Result<(std::sync::Arc<voxel_assets::VoxModel>, usize), StageError> {
    let reference = property_asset(record, "asset");
    let object = property_string(record, "object", "");
    Ok(assets.vox_object(&reference, &object)?)
}

/// Makes a grid painted with the object a model record selects.
fn painted_grid(assets: &mut AssetLibrary, record: &ComponentRecord) -> Result<Grid, StageError> {
    let (model, index) = resolve_object(assets, record)?;
    let object = model
        .objects()
        .get(index)
        .ok_or_else(|| StageError::new("voxel model object is missing"))?;
    Ok(model.new_grid(object, Vec3::ZERO)?)
}

/// Realizes a voxel model as a voxel grid, unless a voxel body supplies it.
struct VoxelModelAdapter;

impl ComponentAdapter for VoxelModelAdapter {
    /// Makes the grid of the model.
    fn create(
        &self,
        stage: &mut Stage,
        context: &mut Context<'_>,
        target: Target<'_>,
    ) -> Result<(), StageError> {
        if target.owner.find_component(keys::VOXEL_BODY).is_some() {
            return Ok(());
        }
        let grid = painted_grid(context.assets, target.record)?;
        stage.create_voxel_grid(target.entity, grid)?;
        Ok(())
    }

    /// Does nothing; the grid is rebuilt to change.
    fn apply(&self, _: &mut Stage, _: &mut Context<'_>, _: Target<'_>) -> Result<(), StageError> {
        Ok(())
    }

    /// Destroys the grid unless a body owns it.
    fn remove(&self, stage: &mut Stage, entity: Handle) {
        if let Some(grid) = stage.find_voxel_grid(entity)
            && stage.find_voxel_body(entity).is_none()
        {
            stage.destroy_component(ComponentKind::VoxelGrid, grid);
        }
    }

    /// The extent of the selected object in metres.
    fn local_bounds(&self, assets: &mut AssetLibrary, record: &ComponentRecord) -> Option<Aabb> {
        let reference = property_asset(record, "asset");
        let object = property_string(record, "object", "");
        assets.vox_local_bounds(&reference, &object).ok()
    }
}

/// Realizes a voxel body from the voxel model on the same entity.
struct VoxelBodyAdapter;

impl ComponentAdapter for VoxelBodyAdapter {
    /// Makes the body and paints its grid from the model.
    fn create(
        &self,
        stage: &mut Stage,
        context: &mut Context<'_>,
        target: Target<'_>,
    ) -> Result<(), StageError> {
        let model = target
            .owner
            .find_component(keys::VOXEL_MODEL)
            .ok_or_else(|| {
                StageError::new(format!(
                    "voxel body requires a voxel model on {}",
                    target.owner.name
                ))
            })?;
        let (loaded, index) = resolve_object(context.assets, model)?;
        let object = loaded
            .objects()
            .get(index)
            .ok_or_else(|| StageError::new("voxel model object is missing"))?;
        if let Some(existing) = stage.find_voxel_grid(target.entity) {
            stage.destroy_component(ComponentKind::VoxelGrid, existing);
        }
        let mode = property_string(target.record, "mode", "static");
        let kind = match mode.as_str() {
            "dynamic" => BodyKind::Dynamic,
            "kinematic" => BodyKind::Kinematic,
            _ => BodyKind::Static,
        };
        let anchor_below =
            i32::try_from(property_int(target.record, "anchor_below", -1)).unwrap_or(-1);
        let body = stage.create_voxel_body(
            target.entity,
            VoxelBodyConfig {
                dims: object.dims,
                kind,
                anchor_below,
            },
        )?;
        let grid = stage
            .voxel_body_grid(body)
            .and_then(|handle| stage.voxel_grid_mut(handle))
            .ok_or_else(|| StageError::new("voxel body has no grid"))?;
        loaded.paint(grid, object)?;
        Ok(())
    }

    /// Does nothing; the body is rebuilt to change.
    fn apply(&self, _: &mut Stage, _: &mut Context<'_>, _: Target<'_>) -> Result<(), StageError> {
        Ok(())
    }

    /// Destroys the body.
    fn remove(&self, stage: &mut Stage, entity: Handle) {
        if let Some(body) = stage.find_voxel_body(entity) {
            stage.destroy_component(ComponentKind::VoxelBody, body);
        }
    }
}

/// Realizes and updates a camera.
struct CameraAdapter;

impl ComponentAdapter for CameraAdapter {
    /// Makes the camera and applies the record.
    fn create(
        &self,
        stage: &mut Stage,
        context: &mut Context<'_>,
        target: Target<'_>,
    ) -> Result<(), StageError> {
        stage.create_camera_on(target.entity)?;
        self.apply(stage, context, target)
    }

    /// Sets the projection and offsets of the camera.
    fn apply(
        &self,
        stage: &mut Stage,
        _: &mut Context<'_>,
        target: Target<'_>,
    ) -> Result<(), StageError> {
        let Some(handle) = stage.find_camera(target.entity) else {
            return Ok(());
        };
        let Some(camera) = stage.camera_mut(handle) else {
            return Ok(());
        };
        let record = target.record;
        camera.orthographic =
            property_string(record, "projection", "perspective") == "orthographic";
        camera.keep_width = property_string(record, "keep_aspect", "height") == "width";
        camera.set_fov_degrees(property_float(record, "fov_degrees", 75.0));
        camera.set_size(property_float(record, "size", 1.0));
        camera.set_clip_range(ClipRange {
            z_near: property_float(record, "z_near", 0.05),
            z_far: property_float(record, "z_far", 4000.0),
        });
        camera.h_offset = property_float(record, "h_offset", 0.0);
        camera.v_offset = property_float(record, "v_offset", 0.0);
        Ok(())
    }

    /// Destroys the camera.
    fn remove(&self, stage: &mut Stage, entity: Handle) {
        if let Some(camera) = stage.find_camera(entity) {
            stage.destroy_component(ComponentKind::Camera, camera);
        }
    }
}

/// Realizes and updates a directional, point or spot light.
struct LightAdapter(LightKind);

impl ComponentAdapter for LightAdapter {
    /// Makes the light and applies the record.
    fn create(
        &self,
        stage: &mut Stage,
        context: &mut Context<'_>,
        target: Target<'_>,
    ) -> Result<(), StageError> {
        stage.create_light(self.0, target.entity)?;
        self.apply(stage, context, target)
    }

    /// Sets the light's settings from the record.
    fn apply(
        &self,
        stage: &mut Stage,
        _: &mut Context<'_>,
        target: Target<'_>,
    ) -> Result<(), StageError> {
        let Some(handle) = stage.find_light(self.0, target.entity) else {
            return Ok(());
        };
        let Some(light) = stage.light_mut(self.0, handle) else {
            return Ok(());
        };
        let record = target.record;
        light.color = frame_color(property_color(
            record,
            "color",
            voxel_document::Color::default(),
        ));
        light.set_energy(property_float(record, "energy", 1.0));
        light.shadow = property_bool(record, "shadow", true);
        match self.0 {
            LightKind::Directional => {
                light.set_angular_size(property_float(record, "angular_size", 1.0));
                light.cloud_shadow = property_bool(record, "cloud_shadow", true);
            }
            LightKind::Point => {
                light.set_range(property_float(record, "range", 5.0));
                light.set_size(property_float(record, "size", 0.0));
            }
            LightKind::Spot => {
                light.set_range(property_float(record, "range", 5.0));
                light.set_size(property_float(record, "size", 0.0));
                light.set_angle(property_float(record, "angle_degrees", 45.0));
                light.set_angle_blend(property_float(record, "angle_blend", 0.15));
            }
        }
        Ok(())
    }

    /// Destroys the light.
    fn remove(&self, stage: &mut Stage, entity: Handle) {
        if let Some(light) = stage.find_light(self.0, entity) {
            let kind = match self.0 {
                LightKind::Directional => ComponentKind::DirectionalLight,
                LightKind::Point => ComponentKind::PointLight,
                LightKind::Spot => ComponentKind::SpotLight,
            };
            stage.destroy_component(kind, light);
        }
    }
}

/// Fails when an audio resource a record names cannot be loaded: a resource
/// document by its extension, otherwise an audio file whose header is read.
fn check_resource(assets: &mut AssetLibrary, reference: &AssetReference) -> Result<(), StageError> {
    if !reference.asset.valid() {
        return Ok(());
    }
    let path = assets.resolve(reference)?;
    if path.ends_with(".audio") {
        assets.audio_resource(&path)?;
    } else {
        assets.audio_clip_info(&path)?;
    }
    Ok(())
}

/// The audio bus a record names, or a fallback.
fn bus_of(record: &ComponentRecord, fallback: &str) -> String {
    let name = property_string(record, "bus", "");
    if name.is_empty() {
        fallback.to_owned()
    } else {
        name
    }
}

/// Realizes and updates an audio source as data.
struct AudioSourceAdapter;

impl ComponentAdapter for AudioSourceAdapter {
    /// Makes the record and applies it.
    fn create(
        &self,
        stage: &mut Stage,
        context: &mut Context<'_>,
        target: Target<'_>,
    ) -> Result<(), StageError> {
        let record = source_record(context, target)?;
        stage.create_audio_source(target.entity, record)?;
        Ok(())
    }

    /// Replaces the settings of the source.
    fn apply(
        &self,
        stage: &mut Stage,
        context: &mut Context<'_>,
        target: Target<'_>,
    ) -> Result<(), StageError> {
        let mut record = source_record(context, target)?;
        if let Some(handle) = stage.find(target.entity, ComponentKind::AudioSource)
            && let Some(existing) = stage.audio_sources.get_mut(handle)
        {
            record.transform = existing.transform;
            *existing = record;
        }
        Ok(())
    }

    /// Destroys the source.
    fn remove(&self, stage: &mut Stage, entity: Handle) {
        if let Some(handle) = stage.find(entity, ComponentKind::AudioSource) {
            stage.destroy_component(ComponentKind::AudioSource, handle);
        }
    }
}

/// The audio source a record describes.
fn source_record(
    context: &mut Context<'_>,
    target: Target<'_>,
) -> Result<AudioSourceRecord, StageError> {
    let record = target.record;
    let resource = property_asset(record, "resource");
    check_resource(context.assets, &resource)?;
    Ok(AudioSourceRecord {
        transform: voxel_math::Transform::IDENTITY,
        enabled: record.enabled,
        resource,
        bus: bus_of(record, "effects"),
        gain: property_float(record, "gain", 1.0),
        pitch: property_float(record, "pitch", 1.0),
        looping: property_bool(record, "loop", false),
        spatial: property_bool(record, "spatial", true),
        attenuation: property_string(record, "attenuation", "inverse"),
        minimum_distance: property_float(record, "minimum_distance", 1.0),
        maximum_distance: property_float(record, "maximum_distance", 100.0),
        cone_inner_degrees: property_float(record, "cone_inner_degrees", 360.0),
        cone_outer_degrees: property_float(record, "cone_outer_degrees", 360.0),
        cone_outer_gain: property_float(record, "cone_outer_gain", 0.0),
        doppler: property_bool(record, "doppler", false),
        doppler_scale: property_float(record, "doppler_scale", 1.0),
        reverb_send: property_float(record, "reverb_send", 0.0),
        priority: i32::try_from(property_int(record, "priority", 0)).unwrap_or(0),
        occlusion: property_bool(record, "occlusion", true),
        autoplay: property_bool(record, "autoplay", false),
    })
}

/// Realizes and updates an audio listener as data.
struct AudioListenerAdapter;

impl AudioListenerAdapter {
    /// The listener a record describes.
    fn record(target: Target<'_>) -> AudioListenerRecord {
        AudioListenerRecord {
            transform: voxel_math::Transform::IDENTITY,
            enabled: target.record.enabled,
            gain: property_float(target.record, "gain", 1.0),
            active: property_bool(target.record, "active", true),
        }
    }
}

impl ComponentAdapter for AudioListenerAdapter {
    /// Makes the record.
    fn create(
        &self,
        stage: &mut Stage,
        _: &mut Context<'_>,
        target: Target<'_>,
    ) -> Result<(), StageError> {
        stage.create_audio_listener(target.entity, Self::record(target))?;
        Ok(())
    }

    /// Replaces the settings of the listener.
    fn apply(
        &self,
        stage: &mut Stage,
        _: &mut Context<'_>,
        target: Target<'_>,
    ) -> Result<(), StageError> {
        let mut record = Self::record(target);
        if let Some(handle) = stage.find(target.entity, ComponentKind::AudioListener)
            && let Some(existing) = stage.audio_listeners.get_mut(handle)
        {
            record.transform = existing.transform;
            *existing = record;
        }
        Ok(())
    }

    /// Destroys the listener.
    fn remove(&self, stage: &mut Stage, entity: Handle) {
        if let Some(handle) = stage.find(entity, ComponentKind::AudioListener) {
            stage.destroy_component(ComponentKind::AudioListener, handle);
        }
    }
}

/// Realizes and updates an audio zone as data.
struct AudioZoneAdapter;

/// The audio zone a record describes.
fn zone_record(
    context: &mut Context<'_>,
    target: Target<'_>,
) -> Result<AudioZoneRecord, StageError> {
    let record = target.record;
    let ambience = property_asset(record, "ambience");
    check_resource(context.assets, &ambience)?;
    Ok(AudioZoneRecord {
        transform: voxel_math::Transform::IDENTITY,
        enabled: record.enabled,
        half_extents: property_vec3(record, "half_extents", Vec3::new(2.0, 2.0, 2.0)),
        priority: i32::try_from(property_int(record, "priority", 0)).unwrap_or(0),
        exclusive: property_bool(record, "exclusive", false),
        transition_distance: property_float(record, "transition_distance", 1.0),
        transition_seconds: property_float(record, "transition_seconds", 0.35),
        reverb_send: property_float(record, "reverb_send", 0.0),
        reverb_decay: property_float(record, "reverb_decay", 1.2),
        reverb_damping: property_float(record, "reverb_damping", 0.5),
        high_frequency_damping: property_float(record, "high_frequency_damping", 0.0),
        ambient_gain: property_float(record, "ambient_gain", 1.0),
        ambience,
    })
}

impl ComponentAdapter for AudioZoneAdapter {
    /// Makes the record.
    fn create(
        &self,
        stage: &mut Stage,
        context: &mut Context<'_>,
        target: Target<'_>,
    ) -> Result<(), StageError> {
        let record = zone_record(context, target)?;
        stage.create_audio_zone(target.entity, record)?;
        Ok(())
    }

    /// Replaces the settings of the zone.
    fn apply(
        &self,
        stage: &mut Stage,
        context: &mut Context<'_>,
        target: Target<'_>,
    ) -> Result<(), StageError> {
        let mut record = zone_record(context, target)?;
        if let Some(handle) = stage.find(target.entity, ComponentKind::AudioZone)
            && let Some(existing) = stage.audio_zones.get_mut(handle)
        {
            record.transform = existing.transform;
            *existing = record;
        }
        Ok(())
    }

    /// Destroys the zone.
    fn remove(&self, stage: &mut Stage, entity: Handle) {
        if let Some(handle) = stage.find(entity, ComponentKind::AudioZone) {
            stage.destroy_component(ComponentKind::AudioZone, handle);
        }
    }
}

/// Realizes and updates an animation player as data.
struct AnimationPlayerAdapter;

/// The animation player a record describes; its clips are loaded.
fn player_record(
    context: &mut Context<'_>,
    target: Target<'_>,
) -> Result<AnimationPlayerRecord, StageError> {
    let record = target.record;
    let mut clips = Vec::new();
    if let Some(list) = property_of(record, "clips") {
        for item in &list.items {
            if !item.asset.asset.valid() {
                continue;
            }
            let clip = context.assets.animation_clip_of(&item.asset)?;
            clips.push(PlayerClip {
                name: clip.name.clone(),
                asset: item.asset.clone(),
            });
        }
    }
    Ok(AnimationPlayerRecord {
        enabled: record.enabled,
        clips,
        speed: property_float(record, "speed", 1.0),
        blend: property_float(record, "blend", 0.0),
        capture: property_float(record, "capture", 0.0),
        root_motion: property_string(record, "root_motion", ""),
        autoplay: property_string(record, "autoplay", ""),
    })
}

impl ComponentAdapter for AnimationPlayerAdapter {
    /// Makes the record.
    fn create(
        &self,
        stage: &mut Stage,
        context: &mut Context<'_>,
        target: Target<'_>,
    ) -> Result<(), StageError> {
        let record = player_record(context, target)?;
        stage.create_animation_player(target.entity, record)?;
        Ok(())
    }

    /// Replaces the settings and clips of the player.
    fn apply(
        &self,
        stage: &mut Stage,
        context: &mut Context<'_>,
        target: Target<'_>,
    ) -> Result<(), StageError> {
        let record = player_record(context, target)?;
        if let Some(handle) = stage.find(target.entity, ComponentKind::AnimationPlayer)
            && let Some(existing) = stage.animation_players.get_mut(handle)
        {
            *existing = record;
        }
        Ok(())
    }

    /// Destroys the player.
    fn remove(&self, stage: &mut Stage, entity: Handle) {
        if let Some(handle) = stage.find(entity, ComponentKind::AnimationPlayer) {
            stage.destroy_component(ComponentKind::AnimationPlayer, handle);
        }
    }
}

/// Realizes and updates a particle emitter.
struct ParticleEmitterAdapter;

impl ComponentAdapter for ParticleEmitterAdapter {
    /// Makes the emitter and applies the record.
    fn create(
        &self,
        stage: &mut Stage,
        context: &mut Context<'_>,
        target: Target<'_>,
    ) -> Result<(), StageError> {
        stage.create_particle_emitter(target.entity)?;
        self.apply(stage, context, target)
    }

    /// Sets the effect and settings of the emitter.
    fn apply(
        &self,
        stage: &mut Stage,
        context: &mut Context<'_>,
        target: Target<'_>,
    ) -> Result<(), StageError> {
        let Some(handle) = stage.find(target.entity, ComponentKind::ParticleEmitter) else {
            return Ok(());
        };
        let record = target.record;
        let reference = property_asset(record, "effect");
        let effect = effect_handle(&mut stage.particles, context.assets, &reference)?;
        let Some(emitter) = stage.particles.emitter_mut(tagged(handle)) else {
            return Ok(());
        };
        emitter.set_effect(effect);
        emitter.set_enabled(record.enabled);
        emitter.set_speed_scale(property_float(record, "speed_scale", 1.0));
        emitter.set_amount_ratio(property_float(record, "amount_ratio", 1.0));
        emitter.set_tint(property_color(
            record,
            "tint",
            voxel_document::Color::default(),
        ));
        let seed = property_int(record, "seed", 0) as u32;
        if seed != emitter.seed() {
            emitter.set_seed(seed);
            emitter.restart();
        }
        emitter.set_emitting(property_bool(record, "emitting", true));
        Ok(())
    }

    /// Destroys the emitter.
    fn remove(&self, stage: &mut Stage, entity: Handle) {
        if let Some(handle) = stage.find(entity, ComponentKind::ParticleEmitter) {
            stage.destroy_component(ComponentKind::ParticleEmitter, handle);
        }
    }
}

/// Realizes a component record as a control of the control tree.
struct UiAdapter(String);

impl ComponentAdapter for UiAdapter {
    /// Makes the control, named after the owner, and applies the record.
    fn create(
        &self,
        stage: &mut Stage,
        context: &mut Context<'_>,
        target: Target<'_>,
    ) -> Result<(), StageError> {
        if stage.find_ui_node(target.entity).is_some() {
            return Ok(());
        }
        let node = stage.attach_ui_node(target.entity, &self.0)?;
        stage.ui_mut().set_name(node, &target.owner.name);
        self.apply(stage, context, target)
    }

    /// Applies the record's properties to the control.
    fn apply(
        &self,
        stage: &mut Stage,
        _: &mut Context<'_>,
        target: Target<'_>,
    ) -> Result<(), StageError> {
        if let Some(node) = stage.find_ui_node(target.entity) {
            stage.ui_mut().apply_record(node, &self.0, target.record);
        }
        Ok(())
    }

    /// Destroys the control.
    fn remove(&self, stage: &mut Stage, entity: Handle) {
        stage.detach_ui_node(entity);
    }
}
