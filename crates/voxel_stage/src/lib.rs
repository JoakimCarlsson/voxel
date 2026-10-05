//! The live scene the editor previews: the entities of a document realized
//! into component stores, the adapters that realize and update them, the
//! particles that run, and the assembly of the render frame.
//!
//! The stage replaces the C++ `Scene` for the editor. Physics, audio and
//! animation components are kept as data and never run; particles are live and
//! collide with the voxel grids. Nothing here knows a window or a graphics
//! device.
//!
//! Modules:
//!
//! - `stage`: [`Stage`], its entities and component stores
//! - `adapters`: [`ComponentAdapter`] of each built-in component type
//! - `realize`: realizing documents, [`sync_node`] and [`Realization`]
//! - `bounds`: the boxes of authored nodes
//! - `preview`: a document realized for previewing
//! - `frame`: [`Stage::render_frame`]
//! - `environment`: the environment, weather and world volume
//! - `particles`: effect loading, particle collision and frame conversion
//! - `ui`: the interface controls

pub mod adapters;
pub mod bounds;
pub mod camera;
pub mod environment;
pub mod error;
mod frame;
pub mod light;
pub mod particles;
pub mod preview;
pub mod props;
pub mod realize;
pub mod records;
pub mod stage;
pub mod ui;

pub use adapters::{ComponentAdapter, Context, Target, adapter_for};
pub use camera::Camera;
pub use environment::{SceneEnvironment, WeatherImage, editor_environment};
pub use error::StageError;
pub use light::Light;
pub use preview::{Preview, apply_preview_environment};
pub use realize::{
    Realization, RealizeConfig, RealizedBehavior, RealizedEntity, default_config,
    destroy_realization, realize_document, realize_scene, sync_node,
};
pub use records::{
    AnimationPlayerRecord, AudioListenerRecord, AudioSourceRecord, AudioZoneRecord, Body,
    GridEntry, PlayerClip, VoxelBodyConfig, default_palette,
};
pub use stage::Stage;
pub use ui::StageUi;
