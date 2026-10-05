//! The flat byte layout of documents, settings, JSON values, schemas and
//! diagnostics that crosses the boundary, mirrored by `document_bridge.hpp`.
//!
//! Everything is little-endian. A string is a `u32` length and its bytes, an
//! identifier two `u64` (high, then low), a transform twelve `f32` (the basis
//! columns x, y, z, then the origin) and a colour three `f32`. Every field of a
//! record is written, in declaration order, whether or not its type uses it, so
//! that a value survives the round trip unchanged.

use voxel_animation::{
    Clip, Ease, Easing, Interpolation, Key, LoopMode, Marker, Track, TrackKind, Transition,
};
use voxel_audio::{Range, SelectionMode};
use voxel_document::Color;
use voxel_document::{
    Acoustics, AmbientSource, AssetReference, Atmosphere, AudioEntry, AudioResource, AutoExposure,
    BackgroundMode, Billboard, Blend, ClipAsset, Clouds, Collision, CollisionMode, ComponentRecord,
    ComponentSchema, ComponentSource, Curve, CurveInterpolation, CurvePoint, DestructionSettings,
    Diagnostic, Draw, Emission, EmissionShape, EntityAsset, EntityDocument, EntityRecord,
    EntityReference, EnumOption, EnvironmentSettings, ExposureMode, Field, FieldCover, Fog,
    GameSchema, Gas, Gradient, GradientStop, Layer, Light, Parameter, ParticleColor,
    ParticleEffect, PhysicsSettings, PrefabInstanceRecord, ProjectSettings, PropertyEntry,
    PropertyOverride, PropertySchema, PropertyType, PropertyValue, SceneAsset, SceneSettings,
    Severity, Shading, SkyModel, Sprite, SubEmitter, SubEmitterMode, Tonemapper, Turbulence, Value,
};

use super::wire::{Reader, Writer};

/// The tag of a JSON null.
const JSON_NULL: u8 = 0;
/// The tag of a JSON boolean.
const JSON_BOOL: u8 = 1;
/// The tag of a JSON number.
const JSON_NUMBER: u8 = 2;
/// The tag of a JSON string.
const JSON_STRING: u8 = 3;
/// The tag of a JSON array.
const JSON_ARRAY: u8 = 4;
/// The tag of a JSON object.
const JSON_OBJECT: u8 = 5;

/// Appends a JSON value: a tag, then the body of its kind.
pub(super) fn put_json(out: &mut Writer, value: &Value) -> Result<(), String> {
    match value {
        Value::Null => out.u8(JSON_NULL),
        Value::Bool(flag) => {
            out.u8(JSON_BOOL);
            out.bool(*flag);
        }
        Value::Number(number) => {
            out.u8(JSON_NUMBER);
            out.f64(*number);
        }
        Value::String(text) => {
            out.u8(JSON_STRING);
            out.str(text)?;
        }
        Value::Array(items) => {
            out.u8(JSON_ARRAY);
            out.len(items.len())?;
            for item in items {
                put_json(out, item)?;
            }
        }
        Value::Object(members) => {
            out.u8(JSON_OBJECT);
            out.len(members.len())?;
            for (key, member) in members {
                out.str(key)?;
                put_json(out, member)?;
            }
        }
    }
    Ok(())
}

/// Reads a JSON value written by [`put_json`].
pub(super) fn get_json(input: &mut Reader<'_>) -> Result<Value, String> {
    Ok(match input.u8()? {
        JSON_NULL => Value::Null,
        JSON_BOOL => Value::Bool(input.bool()?),
        JSON_NUMBER => Value::Number(input.f64()?),
        JSON_STRING => Value::String(input.str()?),
        JSON_ARRAY => {
            let count = input.count()?;
            let mut items = Vec::with_capacity(count);
            for _ in 0..count {
                items.push(get_json(input)?);
            }
            Value::Array(items)
        }
        JSON_OBJECT => {
            let count = input.count()?;
            let mut members = Vec::with_capacity(count);
            for _ in 0..count {
                let key = input.str()?;
                members.push((key, get_json(input)?));
            }
            Value::Object(members)
        }
        _ => return Err("unknown json tag".to_owned()),
    })
}

/// Appends a colour.
fn put_color(out: &mut Writer, value: Color) {
    out.f32(value.r);
    out.f32(value.g);
    out.f32(value.b);
}

/// Reads a colour.
fn get_color(input: &mut Reader<'_>) -> Result<Color, String> {
    Ok(Color::new(input.f32()?, input.f32()?, input.f32()?))
}

/// Appends an asset reference.
fn put_asset(out: &mut Writer, value: &AssetReference) -> Result<(), String> {
    out.guid(value.asset);
    out.str(&value.last_known_path)
}

/// Reads an asset reference.
fn get_asset(input: &mut Reader<'_>) -> Result<AssetReference, String> {
    Ok(AssetReference {
        asset: input.guid()?,
        last_known_path: input.str()?,
    })
}

/// Appends an entity reference.
fn put_entity_reference(out: &mut Writer, value: &EntityReference) -> Result<(), String> {
    out.len(value.instances.len())?;
    for &instance in &value.instances {
        out.guid(instance);
    }
    out.guid(value.entity);
    Ok(())
}

/// Reads an entity reference.
fn get_entity_reference(input: &mut Reader<'_>) -> Result<EntityReference, String> {
    let count = input.count()?;
    let mut instances = Vec::with_capacity(count);
    for _ in 0..count {
        instances.push(input.guid()?);
    }
    Ok(EntityReference {
        instances,
        entity: input.guid()?,
    })
}

/// Appends a property value with every field.
pub(super) fn put_value(out: &mut Writer, value: &PropertyValue) -> Result<(), String> {
    out.u8(value.kind as u8);
    out.bool(value.boolean);
    out.i64(value.integer);
    out.f32(value.number);
    out.str(&value.text)?;
    out.vec3(value.vector);
    put_color(out, value.color);
    out.quat(value.rotation);
    out.transform(&value.transform);
    put_asset(out, &value.asset)?;
    put_entity_reference(out, &value.entity)?;
    out.guid(value.component);
    out.len(value.items.len())?;
    for item in &value.items {
        put_value(out, item)?;
    }
    Ok(())
}

/// Reads a property value.
pub(super) fn get_value(input: &mut Reader<'_>) -> Result<PropertyValue, String> {
    let code = input.u8()?;
    let kind =
        PropertyType::from_code(code).ok_or_else(|| format!("unknown property type {code}"))?;
    let mut value = PropertyValue {
        kind,
        boolean: input.bool()?,
        integer: input.i64()?,
        number: input.f32()?,
        text: input.str()?,
        vector: input.vec3()?,
        color: get_color(input)?,
        rotation: input.quat()?,
        transform: input.transform()?,
        asset: get_asset(input)?,
        entity: get_entity_reference(input)?,
        component: input.guid()?,
        items: Vec::new(),
    };
    let count = input.count()?;
    for _ in 0..count {
        value.items.push(get_value(input)?);
    }
    Ok(value)
}

/// Appends a component record.
fn put_component(out: &mut Writer, component: &ComponentRecord) -> Result<(), String> {
    out.guid(component.id);
    out.str(&component.kind)?;
    out.u32(component.schema_version);
    out.bool(component.enabled);
    out.len(component.properties.len())?;
    for entry in &component.properties {
        out.str(&entry.key)?;
        put_value(out, &entry.value)?;
    }
    Ok(())
}

/// Reads a component record.
fn get_component(input: &mut Reader<'_>) -> Result<ComponentRecord, String> {
    let mut component = ComponentRecord {
        id: input.guid()?,
        kind: input.str()?,
        schema_version: input.u32()?,
        enabled: input.bool()?,
        properties: Vec::new(),
    };
    let count = input.count()?;
    for _ in 0..count {
        component.properties.push(PropertyEntry {
            key: input.str()?,
            value: get_value(input)?,
        });
    }
    Ok(component)
}

/// Appends an entity record.
fn put_entity(out: &mut Writer, entity: &EntityRecord) -> Result<(), String> {
    out.guid(entity.id);
    out.str(&entity.name)?;
    out.transform(&entity.transform);
    out.guid(entity.parent);
    out.i32(entity.order);
    out.bool(entity.active);
    out.len(entity.groups.len())?;
    for group in &entity.groups {
        out.str(group)?;
    }
    out.len(entity.components.len())?;
    for component in &entity.components {
        put_component(out, component)?;
    }
    Ok(())
}

/// Reads an entity record.
fn get_entity(input: &mut Reader<'_>) -> Result<EntityRecord, String> {
    let mut entity = EntityRecord {
        id: input.guid()?,
        name: input.str()?,
        transform: input.transform()?,
        parent: input.guid()?,
        order: input.i32()?,
        active: input.bool()?,
        ..EntityRecord::default()
    };
    let groups = input.count()?;
    for _ in 0..groups {
        entity.groups.push(input.str()?);
    }
    let components = input.count()?;
    for _ in 0..components {
        entity.components.push(get_component(input)?);
    }
    Ok(entity)
}

/// Appends a prefab instance.
pub(super) fn put_instance(
    out: &mut Writer,
    instance: &PrefabInstanceRecord,
) -> Result<(), String> {
    out.guid(instance.id);
    out.str(&instance.name)?;
    out.transform(&instance.transform);
    out.guid(instance.parent);
    out.i32(instance.order);
    out.bool(instance.active);
    put_asset(out, &instance.prefab)?;
    out.len(instance.overrides.len())?;
    for value in &instance.overrides {
        out.guid(value.entity);
        out.guid(value.component);
        out.str(&value.property)?;
        put_value(out, &value.value)?;
    }
    Ok(())
}

/// Reads a prefab instance.
pub(super) fn get_instance(input: &mut Reader<'_>) -> Result<PrefabInstanceRecord, String> {
    let mut instance = PrefabInstanceRecord {
        id: input.guid()?,
        name: input.str()?,
        transform: input.transform()?,
        parent: input.guid()?,
        order: input.i32()?,
        active: input.bool()?,
        prefab: get_asset(input)?,
        overrides: Vec::new(),
    };
    let count = input.count()?;
    for _ in 0..count {
        instance.overrides.push(PropertyOverride {
            entity: input.guid()?,
            component: input.guid()?,
            property: input.str()?,
            value: get_value(input)?,
        });
    }
    Ok(instance)
}

/// Appends the entities and instances of a document.
pub(super) fn put_document(out: &mut Writer, document: &EntityDocument) -> Result<(), String> {
    out.len(document.entities.len())?;
    for entity in &document.entities {
        put_entity(out, entity)?;
    }
    out.len(document.instances.len())?;
    for instance in &document.instances {
        put_instance(out, instance)?;
    }
    Ok(())
}

/// Reads the entities and instances of a document.
pub(super) fn get_document(input: &mut Reader<'_>) -> Result<EntityDocument, String> {
    let mut document = EntityDocument::default();
    let entities = input.count()?;
    for _ in 0..entities {
        document.entities.push(get_entity(input)?);
    }
    let instances = input.count()?;
    for _ in 0..instances {
        document.instances.push(get_instance(input)?);
    }
    Ok(document)
}

/// Appends the settings of a scene file, field by field in declaration order.
fn put_settings(out: &mut Writer, settings: &SceneSettings) {
    let environment = &settings.environment;
    out.u8(environment.background_mode as u8);
    put_color(out, environment.background);
    out.u8(environment.sky_model as u8);
    put_color(out, environment.sky_top);
    put_color(out, environment.sky_horizon);
    put_color(out, environment.sky_ground);
    out.f32(environment.sky_energy);
    out.f32(environment.sky_haze);
    out.f32(environment.star_energy);
    out.vec3(environment.star_axis);
    out.f32(environment.star_rotation);
    out.u8(environment.ambient_source as u8);
    put_color(out, environment.ambient);
    out.f32(environment.ambient_energy);
    out.bool(environment.ambient_occlusion);
    out.f32(environment.ambient_occlusion_distance);
    out.f32(environment.ambient_occlusion_intensity);
    out.bool(environment.soft_shadows_enabled);
    out.f32(environment.shadow_softness);
    out.bool(environment.taa_enabled);
    out.f32(environment.taa_history_weight);
    out.bool(environment.bloom_enabled);
    out.f32(environment.bloom_threshold);
    out.f32(environment.bloom_intensity);
    out.f32(environment.exposure);
    out.u8(environment.exposure_mode as u8);
    let auto = &environment.auto_exposure;
    for value in [auto.minimum, auto.maximum, auto.speed, auto.key] {
        out.f32(value);
    }
    out.u8(environment.tonemapper as u8);
    let fog = &environment.fog;
    out.bool(fog.enabled);
    put_color(out, fog.color);
    for value in [
        fog.density,
        fog.height,
        fog.falloff,
        fog.anisotropy,
        fog.distance,
        fog.ambient,
    ] {
        out.f32(value);
    }
    let clouds = &environment.clouds;
    out.bool(clouds.enabled);
    for value in [
        clouds.coverage,
        clouds.density,
        clouds.kind,
        clouds.bottom,
        clouds.thickness,
        clouds.erosion,
    ] {
        out.f32(value);
    }
    out.vec3(clouds.wind);
    for value in [
        clouds.shadow,
        clouds.shape_scale,
        clouds.detail_scale,
        clouds.weather_scale,
        clouds.extinction,
        clouds.forward_scattering,
        clouds.back_scattering,
        clouds.back_weight,
        clouds.sun_scale,
        clouds.ambient_scale,
        clouds.ambient_dimming,
        clouds.shadow_extent,
    ] {
        out.f32(value);
    }
    let atmosphere = &environment.atmosphere;
    out.f32(atmosphere.planet_radius);
    out.f32(atmosphere.height);
    put_color(out, atmosphere.rayleigh);
    for value in [
        atmosphere.rayleigh_height,
        atmosphere.mie_height,
        atmosphere.mie_anisotropy,
        atmosphere.ozone,
    ] {
        out.f32(value);
    }
    let acoustics = &settings.acoustics;
    for value in [
        acoustics.reverb_send,
        acoustics.reverb_decay,
        acoustics.reverb_damping,
        acoustics.high_frequency_damping,
        acoustics.ambient_gain,
    ] {
        out.f32(value);
    }
    let physics = &settings.physics;
    out.vec3(physics.gravity);
    out.f32(physics.fixed_step_seconds);
    out.u32(physics.substeps);
    out.u32(physics.max_steps_per_frame);
    for value in [
        physics.contact_hertz,
        physics.contact_damping_ratio,
        physics.contact_push_out_speed,
        physics.restitution_threshold,
        physics.linear_slop,
        physics.sleep_velocity_threshold,
        physics.sleep_angular_velocity_threshold,
        physics.time_to_sleep,
    ] {
        out.f32(value);
    }
    out.bool(physics.sleeping_enabled);
    out.bool(physics.continuous_enabled);
    let destruction = &settings.destruction;
    out.bool(destruction.enabled);
    out.f32(destruction.minimum_impact_speed);
    out.f32(destruction.stress_falloff_radius);
    out.f32(destruction.maximum_damage_radius);
    out.guid(settings.starting_camera);
}

/// Reads a background mode code.
fn background_mode(code: u8) -> BackgroundMode {
    if code == BackgroundMode::Sky as u8 {
        BackgroundMode::Sky
    } else {
        BackgroundMode::Color
    }
}

/// Reads the settings of a scene file.
fn get_settings(input: &mut Reader<'_>) -> Result<SceneSettings, String> {
    let environment = EnvironmentSettings {
        background_mode: background_mode(input.u8()?),
        background: get_color(input)?,
        sky_model: if input.u8()? == SkyModel::Physical as u8 {
            SkyModel::Physical
        } else {
            SkyModel::Gradient
        },
        sky_top: get_color(input)?,
        sky_horizon: get_color(input)?,
        sky_ground: get_color(input)?,
        sky_energy: input.f32()?,
        sky_haze: input.f32()?,
        star_energy: input.f32()?,
        star_axis: input.vec3()?,
        star_rotation: input.f32()?,
        ambient_source: if input.u8()? == AmbientSource::Color as u8 {
            AmbientSource::Color
        } else {
            AmbientSource::Sky
        },
        ambient: get_color(input)?,
        ambient_energy: input.f32()?,
        ambient_occlusion: input.bool()?,
        ambient_occlusion_distance: input.f32()?,
        ambient_occlusion_intensity: input.f32()?,
        soft_shadows_enabled: input.bool()?,
        shadow_softness: input.f32()?,
        taa_enabled: input.bool()?,
        taa_history_weight: input.f32()?,
        bloom_enabled: input.bool()?,
        bloom_threshold: input.f32()?,
        bloom_intensity: input.f32()?,
        exposure: input.f32()?,
        exposure_mode: if input.u8()? == ExposureMode::Auto as u8 {
            ExposureMode::Auto
        } else {
            ExposureMode::Manual
        },
        auto_exposure: AutoExposure {
            minimum: input.f32()?,
            maximum: input.f32()?,
            speed: input.f32()?,
            key: input.f32()?,
        },
        tonemapper: if input.u8()? == Tonemapper::Linear as u8 {
            Tonemapper::Linear
        } else {
            Tonemapper::Aces
        },
        fog: Fog {
            enabled: input.bool()?,
            color: get_color(input)?,
            density: input.f32()?,
            height: input.f32()?,
            falloff: input.f32()?,
            anisotropy: input.f32()?,
            distance: input.f32()?,
            ambient: input.f32()?,
        },
        clouds: Clouds {
            enabled: input.bool()?,
            coverage: input.f32()?,
            density: input.f32()?,
            kind: input.f32()?,
            bottom: input.f32()?,
            thickness: input.f32()?,
            erosion: input.f32()?,
            wind: input.vec3()?,
            shadow: input.f32()?,
            shape_scale: input.f32()?,
            detail_scale: input.f32()?,
            weather_scale: input.f32()?,
            extinction: input.f32()?,
            forward_scattering: input.f32()?,
            back_scattering: input.f32()?,
            back_weight: input.f32()?,
            sun_scale: input.f32()?,
            ambient_scale: input.f32()?,
            ambient_dimming: input.f32()?,
            shadow_extent: input.f32()?,
        },
        atmosphere: Atmosphere {
            planet_radius: input.f32()?,
            height: input.f32()?,
            rayleigh: get_color(input)?,
            rayleigh_height: input.f32()?,
            mie_height: input.f32()?,
            mie_anisotropy: input.f32()?,
            ozone: input.f32()?,
        },
    };
    let acoustics = Acoustics {
        reverb_send: input.f32()?,
        reverb_decay: input.f32()?,
        reverb_damping: input.f32()?,
        high_frequency_damping: input.f32()?,
        ambient_gain: input.f32()?,
    };
    let physics = PhysicsSettings {
        gravity: input.vec3()?,
        fixed_step_seconds: input.f32()?,
        substeps: input.u32()?,
        max_steps_per_frame: input.u32()?,
        contact_hertz: input.f32()?,
        contact_damping_ratio: input.f32()?,
        contact_push_out_speed: input.f32()?,
        restitution_threshold: input.f32()?,
        linear_slop: input.f32()?,
        sleep_velocity_threshold: input.f32()?,
        sleep_angular_velocity_threshold: input.f32()?,
        time_to_sleep: input.f32()?,
        sleeping_enabled: input.bool()?,
        continuous_enabled: input.bool()?,
    };
    let destruction = DestructionSettings {
        enabled: input.bool()?,
        minimum_impact_speed: input.f32()?,
        stress_falloff_radius: input.f32()?,
        maximum_damage_radius: input.f32()?,
    };
    Ok(SceneSettings {
        environment,
        acoustics,
        physics,
        destruction,
        starting_camera: input.guid()?,
    })
}

/// Appends a scene: identity, entities and settings.
pub(super) fn put_scene(out: &mut Writer, scene: &SceneAsset) -> Result<(), String> {
    out.guid(scene.id);
    put_document(out, &scene.content)?;
    put_settings(out, &scene.settings);
    Ok(())
}

/// Reads a scene.
pub(super) fn get_scene(input: &mut Reader<'_>) -> Result<SceneAsset, String> {
    Ok(SceneAsset {
        id: input.guid()?,
        content: get_document(input)?,
        settings: get_settings(input)?,
    })
}

/// Appends a prefab or interface file: identity and entities.
pub(super) fn put_entity_asset(out: &mut Writer, asset: &EntityAsset) -> Result<(), String> {
    out.guid(asset.id);
    put_document(out, &asset.content)
}

/// Reads a prefab or interface file.
pub(super) fn get_entity_asset(input: &mut Reader<'_>) -> Result<EntityAsset, String> {
    Ok(EntityAsset {
        id: input.guid()?,
        content: get_document(input)?,
    })
}

/// Appends the descriptions of component types.
pub(super) fn put_schemas(out: &mut Writer, types: &[ComponentSchema]) -> Result<(), String> {
    out.len(types.len())?;
    for schema in types {
        out.str(&schema.key)?;
        out.str(&schema.label)?;
        out.str(&schema.category)?;
        out.u32(schema.schema_version);
        out.u8(schema.source as u8);
        out.bool(schema.allow_multiple);
        out.bool(schema.removable);
        out.len(schema.required_types.len())?;
        for required in &schema.required_types {
            out.str(required)?;
        }
        out.len(schema.conflicting_types.len())?;
        for conflict in &schema.conflicting_types {
            out.str(conflict)?;
        }
        out.len(schema.properties.len())?;
        for property in &schema.properties {
            out.str(&property.key)?;
            out.str(&property.label)?;
            out.u8(property.kind as u8);
            put_value(out, &property.default_value)?;
            out.len(property.options.len())?;
            for option in &property.options {
                out.str(&option.key)?;
                out.str(&option.label)?;
            }
            out.u8(property.element_type as u8);
            out.u32(property.max_items);
            out.f32(property.minimum);
            out.f32(property.maximum);
            out.f32(property.step);
        }
    }
    Ok(())
}

/// Reads a property type code.
fn get_property_type(input: &mut Reader<'_>) -> Result<PropertyType, String> {
    let code = input.u8()?;
    PropertyType::from_code(code).ok_or_else(|| format!("unknown property type {code}"))
}

/// Reads the descriptions of component types.
pub(super) fn get_schemas(input: &mut Reader<'_>) -> Result<Vec<ComponentSchema>, String> {
    let types = input.count()?;
    let mut result = Vec::with_capacity(types);
    for _ in 0..types {
        let mut schema = ComponentSchema {
            key: input.str()?,
            label: input.str()?,
            category: input.str()?,
            schema_version: input.u32()?,
            source: if input.u8()? == ComponentSource::Game as u8 {
                ComponentSource::Game
            } else {
                ComponentSource::Engine
            },
            allow_multiple: input.bool()?,
            removable: input.bool()?,
            ..ComponentSchema::default()
        };
        let required = input.count()?;
        for _ in 0..required {
            schema.required_types.push(input.str()?);
        }
        let conflicting = input.count()?;
        for _ in 0..conflicting {
            schema.conflicting_types.push(input.str()?);
        }
        let count = input.count()?;
        for _ in 0..count {
            let mut property = PropertySchema {
                key: input.str()?,
                label: input.str()?,
                kind: get_property_type(input)?,
                default_value: get_value(input)?,
                ..PropertySchema::default()
            };
            let options = input.count()?;
            for _ in 0..options {
                property.options.push(EnumOption {
                    key: input.str()?,
                    label: input.str()?,
                });
            }
            property.element_type = get_property_type(input)?;
            property.max_items = input.u32()?;
            property.minimum = input.f32()?;
            property.maximum = input.f32()?;
            property.step = input.f32()?;
            schema.properties.push(property);
        }
        result.push(schema);
    }
    Ok(result)
}

/// Appends a game schema.
pub(super) fn put_game_schema(out: &mut Writer, schema: &GameSchema) -> Result<(), String> {
    out.u32(schema.protocol_version);
    out.str(&schema.build_id)?;
    out.str(&schema.fingerprint)?;
    put_schemas(out, &schema.types)
}

/// Reads a game schema.
pub(super) fn get_game_schema(input: &mut Reader<'_>) -> Result<GameSchema, String> {
    Ok(GameSchema {
        protocol_version: input.u32()?,
        build_id: input.str()?,
        fingerprint: input.str()?,
        types: get_schemas(input)?,
    })
}

/// Appends a clip file.
pub(super) fn put_clip(out: &mut Writer, asset: &ClipAsset) -> Result<(), String> {
    out.guid(asset.id);
    out.str(&asset.name)?;
    out.f32(asset.clip.duration);
    out.u8(asset.clip.loop_mode as u8);
    out.f32(asset.step_seconds);
    out.len(asset.clip.tracks.len())?;
    for track in &asset.clip.tracks {
        out.u8(track.kind.code() as u8);
        out.u8(track.interpolation as u8);
        out.str(&track.target)?;
        out.bool(track.enabled);
        out.len(track.keys.len())?;
        for key in &track.keys {
            out.f32(key.time);
            out.vec3(key.vector);
            out.quat(key.rotation);
            out.bool(key.flag);
            out.str(&key.event)?;
            out.u8(key.easing.transition.code() as u8);
            out.u8(key.easing.ease.code() as u8);
        }
    }
    out.len(asset.clip.markers.len())?;
    for marker in &asset.clip.markers {
        out.str(&marker.name)?;
        out.f32(marker.time);
    }
    Ok(())
}

/// Reads a clip file.
pub(super) fn get_clip(input: &mut Reader<'_>) -> Result<ClipAsset, String> {
    let id = input.guid()?;
    let name = input.str()?;
    let duration = input.f32()?;
    let loop_mode = LoopMode::from_code(u32::from(input.u8()?));
    let step_seconds = input.f32()?;
    let mut clip = Clip {
        duration,
        loop_mode,
        tracks: Vec::new(),
        markers: Vec::new(),
    };
    let tracks = input.count()?;
    for _ in 0..tracks {
        let mut track = Track {
            kind: TrackKind::from_code(u32::from(input.u8()?)),
            interpolation: Interpolation::from_code(u32::from(input.u8()?)),
            target: input.str()?,
            enabled: input.bool()?,
            keys: Vec::new(),
        };
        let keys = input.count()?;
        for _ in 0..keys {
            track.keys.push(Key {
                time: input.f32()?,
                vector: input.vec3()?,
                rotation: input.quat()?,
                flag: input.bool()?,
                event: input.str()?,
                easing: Easing {
                    transition: Transition::from_code(u32::from(input.u8()?)),
                    ease: Ease::from_code(u32::from(input.u8()?)),
                },
            });
        }
        clip.tracks.push(track);
    }
    let markers = input.count()?;
    for _ in 0..markers {
        clip.markers.push(Marker {
            name: input.str()?,
            time: input.f32()?,
        });
    }
    Ok(ClipAsset {
        id,
        name,
        step_seconds,
        clip,
    })
}

/// The wire code of a selection mode.
const fn mode_code(mode: SelectionMode) -> u8 {
    match mode {
        SelectionMode::Sequential => 0,
        SelectionMode::Shuffle => 1,
        SelectionMode::Random => 2,
    }
}

/// The selection mode a wire code names; random for an unknown code.
const fn mode_from_code(code: u8) -> SelectionMode {
    match code {
        0 => SelectionMode::Sequential,
        1 => SelectionMode::Shuffle,
        _ => SelectionMode::Random,
    }
}

/// Appends an audio resource file.
pub(super) fn put_audio(out: &mut Writer, asset: &AudioResource) -> Result<(), String> {
    out.guid(asset.id);
    out.u8(mode_code(asset.mode));
    out.u32(asset.avoid_recent);
    out.f32(asset.gain.minimum);
    out.f32(asset.gain.maximum);
    out.f32(asset.pitch.minimum);
    out.f32(asset.pitch.maximum);
    out.u32(asset.bus);
    out.len(asset.entries.len())?;
    for entry in &asset.entries {
        out.guid(entry.id);
        put_asset(out, &entry.clip)?;
        out.f32(entry.weight);
        out.f32(entry.gain);
    }
    Ok(())
}

/// Reads an audio resource file.
pub(super) fn get_audio(input: &mut Reader<'_>) -> Result<AudioResource, String> {
    let mut asset = AudioResource {
        id: input.guid()?,
        mode: mode_from_code(input.u8()?),
        avoid_recent: input.u32()?,
        gain: Range {
            minimum: input.f32()?,
            maximum: input.f32()?,
        },
        pitch: Range {
            minimum: input.f32()?,
            maximum: input.f32()?,
        },
        bus: input.u32()?,
        entries: Vec::new(),
    };
    let entries = input.count()?;
    for _ in 0..entries {
        asset.entries.push(AudioEntry {
            id: input.guid()?,
            clip: get_asset(input)?,
            weight: input.f32()?,
            gain: input.f32()?,
        });
    }
    Ok(asset)
}

/// Appends project settings.
pub(super) fn put_project(out: &mut Writer, settings: &ProjectSettings) -> Result<(), String> {
    out.str(&settings.name)?;
    out.str(&settings.game_executable)?;
    out.str(&settings.game_arguments)?;
    out.str(&settings.asset_root)?;
    out.str(&settings.startup_scene)?;
    out.i32(settings.viewport_width);
    out.i32(settings.viewport_height);
    Ok(())
}

/// Reads project settings.
pub(super) fn get_project(input: &mut Reader<'_>) -> Result<ProjectSettings, String> {
    Ok(ProjectSettings {
        name: input.str()?,
        game_executable: input.str()?,
        game_arguments: input.str()?,
        asset_root: input.str()?,
        startup_scene: input.str()?,
        viewport_width: input.i32()?,
        viewport_height: input.i32()?,
    })
}

/// Appends a curve.
fn put_curve(out: &mut Writer, curve: &Curve) -> Result<(), String> {
    out.u8(curve.interpolation as u8);
    out.len(curve.points.len())?;
    for point in &curve.points {
        out.f32(point.offset);
        out.f32(point.value);
    }
    Ok(())
}

/// Reads a curve.
fn get_curve(input: &mut Reader<'_>) -> Result<Curve, String> {
    let code = input.u8()?;
    let interpolation = CurveInterpolation::from_code(code)
        .ok_or_else(|| format!("unknown curve interpolation {code}"))?;
    let count = input.count()?;
    let mut points = Vec::with_capacity(count);
    for _ in 0..count {
        points.push(CurvePoint {
            offset: input.f32()?,
            value: input.f32()?,
        });
    }
    Ok(Curve {
        interpolation,
        points,
    })
}

/// Appends a gradient.
fn put_gradient(out: &mut Writer, gradient: &Gradient) -> Result<(), String> {
    out.len(gradient.stops.len())?;
    for stop in &gradient.stops {
        out.f32(stop.offset);
        put_color(out, stop.value.color);
        out.f32(stop.value.alpha);
    }
    Ok(())
}

/// Reads a gradient.
fn get_gradient(input: &mut Reader<'_>) -> Result<Gradient, String> {
    let count = input.count()?;
    let mut stops = Vec::with_capacity(count);
    for _ in 0..count {
        stops.push(GradientStop {
            offset: input.f32()?,
            value: ParticleColor {
                color: get_color(input)?,
                alpha: input.f32()?,
            },
        });
    }
    Ok(Gradient { stops })
}

/// Reads an enumeration of a particle effect from its wire code.
fn get_keyed<T>(input: &mut Reader<'_>, from_code: fn(u8) -> Option<T>) -> Result<T, String> {
    let code = input.u8()?;
    from_code(code).ok_or_else(|| format!("unknown particle enumeration value {code}"))
}

/// Appends a particle effect file, field by field in declaration order.
pub(super) fn put_particle(out: &mut Writer, effect: &ParticleEffect) -> Result<(), String> {
    out.guid(effect.id);
    out.u32(effect.amount);
    out.f32(effect.lifetime);
    out.bool(effect.one_shot);
    out.f32(effect.preprocess);
    out.f32(effect.explosiveness);
    out.f32(effect.randomness);
    out.f32(effect.lifetime_randomness);
    out.bool(effect.local_coords);
    let emission = &effect.emission;
    out.u8(emission.shape as u8);
    out.vec3(emission.offset);
    out.f32(emission.sphere_radius);
    out.vec3(emission.box_extents);
    out.vec3(emission.ring_axis);
    out.f32(emission.ring_radius);
    out.f32(emission.ring_inner_radius);
    out.f32(emission.ring_height);
    out.vec3(effect.direction);
    out.f32(effect.spread_degrees);
    out.f32(effect.flatness);
    out.f32(effect.inherit_velocity);
    out.vec3(effect.gravity);
    out.f32(effect.wind_influence);
    for parameter in &effect.parameters {
        out.f32(parameter.minimum);
        out.f32(parameter.maximum);
        put_curve(out, &parameter.curve)?;
    }
    put_color(out, effect.color);
    put_gradient(out, &effect.color_ramp)?;
    put_gradient(out, &effect.color_initial_ramp)?;
    put_curve(out, &effect.alpha_curve)?;
    let turbulence = &effect.turbulence;
    out.bool(turbulence.enabled);
    out.f32(turbulence.strength);
    out.f32(turbulence.scale);
    out.vec3(turbulence.speed);
    out.f32(turbulence.speed_random);
    let collision = &effect.collision;
    out.u8(collision.mode as u8);
    out.f32(collision.friction);
    out.f32(collision.bounce);
    out.bool(collision.use_scale);
    let gas = &effect.gas;
    out.bool(gas.enabled);
    out.f32(gas.spacing);
    out.f32(gas.pressure);
    out.f32(gas.viscosity);
    out.f32(gas.stir);
    let sub = &effect.sub_emitter;
    out.u8(sub.mode as u8);
    put_asset(out, &sub.effect)?;
    out.f32(sub.frequency);
    out.u32(sub.amount);
    out.bool(sub.keep_velocity);
    let draw = &effect.draw;
    out.u8(draw.sprite as u8);
    out.u8(draw.billboard as u8);
    out.u8(draw.shading as u8);
    out.u8(draw.blend as u8);
    out.u8(draw.layer as u8);
    for value in [
        draw.size,
        draw.energy,
        draw.emission,
        draw.velocity_stretch,
        draw.soft_distance,
        draw.density,
        draw.ambient_share,
        draw.scatter_anisotropy,
        draw.scatter_floor,
    ] {
        out.f32(value);
    }
    out.bool(draw.self_shadow);
    out.bool(draw.receive_shadows);
    out.bool(draw.cast_shadows);
    let field = &effect.field;
    out.bool(field.enabled);
    out.vec3(field.extents);
    out.f32(field.density);
    out.vec3(field.velocity);
    out.f32(field.speed_random);
    out.f32(field.size_random);
    out.vec3(field.sway);
    for value in [
        field.sway_frequency,
        field.twinkle,
        field.twinkle_rate,
        field.alpha,
        field.edge_fade,
        field.near_fade_start,
        field.near_fade_end,
        field.minimum_pixels,
    ] {
        out.f32(value);
    }
    out.u8(field.cover as u8);
    out.f32(field.impact_ratio);
    let light = &effect.light;
    out.bool(light.enabled);
    put_color(out, light.color);
    for value in [light.energy, light.range, light.size, light.flicker] {
        out.f32(value);
    }
    out.bool(light.shadow);
    Ok(())
}

/// Reads a particle effect file.
pub(super) fn get_particle(input: &mut Reader<'_>) -> Result<ParticleEffect, String> {
    let mut effect = ParticleEffect {
        id: input.guid()?,
        amount: input.u32()?,
        lifetime: input.f32()?,
        one_shot: input.bool()?,
        preprocess: input.f32()?,
        explosiveness: input.f32()?,
        randomness: input.f32()?,
        lifetime_randomness: input.f32()?,
        local_coords: input.bool()?,
        ..ParticleEffect::default()
    };
    effect.emission = Emission {
        shape: get_keyed(input, EmissionShape::from_code)?,
        offset: input.vec3()?,
        sphere_radius: input.f32()?,
        box_extents: input.vec3()?,
        ring_axis: input.vec3()?,
        ring_radius: input.f32()?,
        ring_inner_radius: input.f32()?,
        ring_height: input.f32()?,
    };
    effect.direction = input.vec3()?;
    effect.spread_degrees = input.f32()?;
    effect.flatness = input.f32()?;
    effect.inherit_velocity = input.f32()?;
    effect.gravity = input.vec3()?;
    effect.wind_influence = input.f32()?;
    for parameter in &mut effect.parameters {
        *parameter = Parameter {
            minimum: input.f32()?,
            maximum: input.f32()?,
            curve: get_curve(input)?,
        };
    }
    effect.color = get_color(input)?;
    effect.color_ramp = get_gradient(input)?;
    effect.color_initial_ramp = get_gradient(input)?;
    effect.alpha_curve = get_curve(input)?;
    effect.turbulence = Turbulence {
        enabled: input.bool()?,
        strength: input.f32()?,
        scale: input.f32()?,
        speed: input.vec3()?,
        speed_random: input.f32()?,
    };
    effect.collision = Collision {
        mode: get_keyed(input, CollisionMode::from_code)?,
        friction: input.f32()?,
        bounce: input.f32()?,
        use_scale: input.bool()?,
    };
    effect.gas = Gas {
        enabled: input.bool()?,
        spacing: input.f32()?,
        pressure: input.f32()?,
        viscosity: input.f32()?,
        stir: input.f32()?,
    };
    effect.sub_emitter = SubEmitter {
        mode: get_keyed(input, SubEmitterMode::from_code)?,
        effect: get_asset(input)?,
        frequency: input.f32()?,
        amount: input.u32()?,
        keep_velocity: input.bool()?,
    };
    effect.draw = Draw {
        sprite: get_keyed(input, Sprite::from_code)?,
        billboard: get_keyed(input, Billboard::from_code)?,
        shading: get_keyed(input, Shading::from_code)?,
        blend: get_keyed(input, Blend::from_code)?,
        layer: get_keyed(input, Layer::from_code)?,
        size: input.f32()?,
        energy: input.f32()?,
        emission: input.f32()?,
        velocity_stretch: input.f32()?,
        soft_distance: input.f32()?,
        density: input.f32()?,
        ambient_share: input.f32()?,
        scatter_anisotropy: input.f32()?,
        scatter_floor: input.f32()?,
        self_shadow: input.bool()?,
        receive_shadows: input.bool()?,
        cast_shadows: input.bool()?,
    };
    effect.field = Field {
        enabled: input.bool()?,
        extents: input.vec3()?,
        density: input.f32()?,
        velocity: input.vec3()?,
        speed_random: input.f32()?,
        size_random: input.f32()?,
        sway: input.vec3()?,
        sway_frequency: input.f32()?,
        twinkle: input.f32()?,
        twinkle_rate: input.f32()?,
        alpha: input.f32()?,
        edge_fade: input.f32()?,
        near_fade_start: input.f32()?,
        near_fade_end: input.f32()?,
        minimum_pixels: input.f32()?,
        cover: get_keyed(input, FieldCover::from_code)?,
        impact_ratio: input.f32()?,
    };
    effect.light = Light {
        enabled: input.bool()?,
        color: get_color(input)?,
        energy: input.f32()?,
        range: input.f32()?,
        size: input.f32()?,
        flicker: input.f32()?,
        shadow: input.bool()?,
    };
    Ok(effect)
}

/// Appends strings.
pub(super) fn put_strings(out: &mut Writer, values: &[String]) -> Result<(), String> {
    out.len(values.len())?;
    for value in values {
        out.str(value)?;
    }
    Ok(())
}

/// Appends diagnostics.
pub(super) fn put_diagnostics(out: &mut Writer, diagnostics: &[Diagnostic]) -> Result<(), String> {
    out.len(diagnostics.len())?;
    for diagnostic in diagnostics {
        out.u8(match diagnostic.severity {
            Severity::Warning => 0,
            Severity::Error => 1,
        });
        out.str(&diagnostic.message)?;
        out.guid(diagnostic.entity);
        out.guid(diagnostic.component);
    }
    Ok(())
}
