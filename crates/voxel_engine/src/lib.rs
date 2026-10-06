//! The game-facing engine API: the [`App`] a game implements, the [`Behavior`]s
//! it attaches to entities, the [`ComponentRegistry`] it registers them in, the
//! [`Runtime`] that loads scenes and runs the behaviours, and the
//! [`Simulation`] a frame loop drives step by step.
//!
//! The live scene is the `voxel_stage` stage, named [`Scene`] here. Nothing in
//! this crate's simulation needs a window or a graphics device, and physics
//! stays deterministic whatever the thread count.
//!
//! A game registers its component types in explicit code, so no behaviour
//! registers itself as a side effect of being linked:
//!
//! ```ignore
//! let mut registry = ComponentRegistry::new();
//! registry.add_behavior(door_schema(), || Box::new(Door::default()));
//! if export_schema_if_requested(&registry, &arguments)? {
//!     return Ok(());
//! }
//! ```
//!
//! Modules:
//!
//! - `app`: the [`App`] trait, its context and the file drop
//! - `behavior`: the [`Behavior`] trait and the context of its callbacks
//! - `registry`: the [`ComponentRegistry`] of component types and factories
//! - `schema`: the export of the game schema the editor reads
//! - `runtime`: the [`Runtime`], its spawns and its lookups
//! - `simulation`: the [`Simulation`] state and the steps of a frame
//! - `services`: the objects a runtime call works on
//! - `scene_file`: reading a scene file
//! - `property`: constructors of property values
//! - `timing`: [`FrameInfo`] and [`FixedFrameInfo`]
//! - `error`: [`EngineError`]
//! - `engine`: [`run`], [`RunOptions`] and the start of a run
//! - `host`: the frame loop's host, over the `host_*` modules of the window,
//!   the input, the interface, the renderer and the profiler
//! - `desktop`: what a game asks of the window and the operating system
//! - `prelude`: what a game imports

mod app;
mod behavior;
pub mod desktop;
mod engine;
mod error;
mod host;
mod host_input;
mod host_profile;
mod host_render;
mod host_ui;
mod host_window;
pub mod prelude;
pub mod property;
mod registry;
mod runtime;
mod scene_file;
mod schema;
mod services;
mod simulation;
mod timing;

pub use app::{App, AppContext, FileDrop};
pub use behavior::{Behavior, BehaviorContext, BehaviorId};
pub use engine::{RunOptions, WindowConfig, WindowMode, parse_run_options, run, run_with_window};
pub use error::{EngineError, EngineResult};
pub use host_input::{Key, MOUSE_BUTTON_COUNT, MouseButton};
pub use registry::{BehaviorFactory, ComponentRegistry};
pub use runtime::{Runtime, SpawnRequest, SpawnResult, SpawnState};
pub use scene_file::load_scene;
pub use schema::{
    EXPORT_SCHEMA_OPTION, export_game_schema, export_schema_if_requested, save_game_schema,
};
pub use services::Services;
pub use simulation::Simulation;
pub use timing::{FixedFrameInfo, FrameInfo};
pub use voxel_animation as animation;
pub use voxel_assets::AssetLibrary;
pub use voxel_audio as audio;
pub use voxel_document as document;
pub use voxel_grid as grid;
pub use voxel_input::{Map as InputMap, State as InputState};
pub use voxel_math as math;
pub use voxel_particles as particles;
pub use voxel_physics as physics;
pub use voxel_render::frame as render;
pub use voxel_scene::SpawnToken;
pub use voxel_slot::Handle;
pub use voxel_stage::Stage as Scene;
pub use voxel_ui as ui;

/// An entity of the scene.
pub type EntityHandle = Handle;
