//! The live scene the editor previews: the entities of a document realized
//! into component stores, the adapters that realize and update them, the
//! particles that run, and the assembly of the render frame.
//!
//! The stage is the single runtime scene of the editor and of games. Physics,
//! audio and animation advance only when a game steps or submits them, so the
//! editor's stage keeps them inert and starts no thread; particles are live and
//! collide with the voxel grids. Nothing here knows a window or a graphics
//! device, and nothing here depends on the authoring crate.
//!
//! Modules:
//!
//! - `stage`: [`Stage`], its entities and component stores
//! - `physics`: the physics world, rigid and static bodies and the fixed step
//! - `voxel_bodies`: voxel bodies and their destruction
//! - `blueprint`: [`VoxelBodyBlueprint`], a voxel body's derived data built
//!   ahead of the body, off the scene's thread
//! - `motion`: transform resolution, body pose writeback and interpolation
//! - `queries`: ray and shape casts, contact and destruction events
//! - `changes`: the log of structural changes
//! - `adapters`: [`ComponentAdapter`] of each built-in component type
//! - `realize`: realizing documents, [`sync_node`] and [`Realization`]
//! - `bounds`: the boxes of authored nodes
//! - `preview`: a document realized for previewing
//! - `frame`: [`Stage::render_frame`]
//! - `environment`: the environment, weather and world volume
//! - `foliage`: [`FoliageWorld`], the patches of blades a frame draws
//! - `water`: [`WaterWorld`], the simulated water field, its forces on bodies
//!   and the patches a frame draws
//! - `audio`: the audio world, its sources, listeners and zones, and the
//!   per-frame submission
//! - `animation`: the animation world, its players, their advance and events
//! - `particles`: effect loading, particle collision and frame conversion
//! - `ui`: the interface controls

pub mod adapters;
mod analysis;
pub mod animation;
pub mod audio;
mod blueprint;
pub mod bounds;
pub mod camera;
mod changes;
mod destruction;
mod entities;
pub mod environment;
pub mod error;
pub mod foliage;
mod frame;
mod handle_set;
pub mod light;
mod motion;
pub mod particles;
pub mod physics;
pub mod preview;
pub mod props;
mod queries;
pub mod realize;
pub mod records;
pub mod stage;
mod structure;
pub mod ui;
mod voxel_bodies;
pub mod water;

pub use adapters::{ComponentAdapter, Context, Target, adapter_for};
pub use animation::{
    AnimationEvent, AnimationStatusEvent, AnimationStatusKind, basis_from_rotation_scale,
    basis_rotation, basis_scale,
};
pub use audio::SceneAudioStats;
pub use blueprint::VoxelBodyBlueprint;
pub use camera::Camera;
pub use changes::{ChangeKind, ChangedComponent, SceneChange};
pub use environment::{SceneEnvironment, WeatherImage, editor_environment};
pub use error::StageError;
pub use foliage::FoliageWorld;
pub use light::Light;
pub use physics::{LOWEST_BODY_HEIGHT, TransformStats, default_destruction_settings};
pub use preview::{Preview, apply_preview_environment};
pub use queries::{
    ContactEvent, ContactPhase, SceneOverlapContact, SceneRayCastHit, SceneShapeCastHit,
    VoxelDestructionEvent,
};
pub use realize::{
    Realization, RealizeConfig, RealizedBehavior, RealizedEntity, default_config,
    destroy_realization, realize_document, realize_scene, sync_node,
};
pub use records::{GridEntry, VoxelBodyConfig, default_palette};
pub use stage::Stage;
pub use ui::{StageUi, UiImage};
pub use voxel_bodies::VOXEL_BODY_ANGULAR_DAMP;
pub use voxel_scene::{
    Body, BodyKind, Break, DestructionStats, Settings as DestructionSettings,
    Split as VoxelBodySplit,
};
pub use water::{WaterColumn, WaterField, WaterSample, WaterWorld};
