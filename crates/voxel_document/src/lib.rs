//! The authored data of the engine: JSON, identifiers, typed properties, entity
//! and prefab records, the component schemas documents are checked against, the
//! scene, prefab and interface file formats, the asset metadata sidecars and the
//! asset pack of a published game.
//!
//! Nothing here knows a window, a device or an engine object. Files are read and
//! written as text, and every failure is a message the side raises.

mod audio_file;
pub mod builtin_schema;
mod clip_file;
pub mod components;
mod files;
mod format;
mod game_schema;
mod guid;
mod json;
pub mod nodes;
mod ops;
mod pack;
mod particle_file;
mod project_file;
mod property;
mod property_json;
mod records;
mod registry;
mod schema;
mod settings;

pub use audio_file::{
    AUDIO_RESOURCE_FORMAT_VERSION, AudioEntry, AudioResource, read_audio_text, validate_audio,
    write_audio_text,
};
pub use builtin_schema::builtin_schemas;
pub use clip_file::{
    CLIP_FORMAT_VERSION, ClipAsset, DEFAULT_STEP_SECONDS, read_clip_text, validate_clip,
    write_clip_text,
};
pub use files::{
    AssetMeta, AssetScan, AudioPolicy, IndexedAsset, describe_io_error, duplicate_asset,
    ensure_asset_meta, load_asset_meta, meta_path, move_asset, read_text_file, recover_asset_moves,
    replace_file, save_asset_meta, scan_assets, write_file,
};
pub use format::{
    EntityAsset, FormatKind, PREFAB_FORMAT_VERSION, SCENE_FORMAT_VERSION, SceneAsset,
    UI_FORMAT_VERSION, read_entity_text, read_scene_text, write_entity_text, write_scene_text,
};
pub use game_schema::{
    GameSchema, SCHEMA_PROTOCOL_VERSION, executable_identity, read_game_schema, write_game_schema,
};
pub use guid::Guid;
pub use json::{Value, parse as parse_json, write as write_json};
pub use ops::{MAX_DEPTH, effective_entity, find_override};
pub use pack::{
    FileRange, PACK_FORMAT_VERSION, PackFile, file_exists, locate_file, mount_pack, read_file,
    write_pack,
};
pub use particle_file::{
    Billboard, Blend, CURVE_MAX_POINTS, Collision, CollisionMode, Curve, CurveInterpolation,
    CurvePoint, Draw, Emission, EmissionShape, FIELD_MAX_DENSITY, Field, FieldCover,
    GRADIENT_MAX_STOPS, Gas, Gradient, GradientStop, Layer, Light, MAX_AMOUNT, PARAMETER_COUNT,
    PARAMETER_KEYS, PARTICLE_FORMAT_VERSION, Parameter, ParticleColor, ParticleEffect,
    SUB_EMITTER_MAX_AMOUNT, Shading, Sprite, SubEmitter, SubEmitterMode, Turbulence,
    read_particle_text, validate_particle, write_particle_text,
};
pub use project_file::{ProjectSettings, read_project_text, write_project_text};
pub use property::{
    AssetReference, Color, EntityReference, PropertyEntry, PropertyType, PropertyValue,
};
pub use records::{
    ComponentRecord, EntityDocument, EntityRecord, PrefabInstanceRecord, PropertyOverride,
};
pub use registry::Registry;
pub use schema::{
    ComponentSchema, ComponentSource, Diagnostic, EnumOption, PropertySchema, SchemaSet, Severity,
    has_errors, validate_document,
};
pub use settings::{
    Acoustics, AmbientSource, Atmosphere, AutoExposure, BackgroundMode, Clouds, DepthOfField,
    DestructionSettings, EnvironmentSettings, ExposureMode, Fog, MotionBlur, PhysicsSettings,
    SceneSettings, SkyModel, Tonemapper, read_environment, write_environment,
};
