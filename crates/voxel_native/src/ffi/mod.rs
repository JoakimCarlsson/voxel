//! The C ABI of the engine's Rust code.
//!
//! Ownership never crosses the boundary. The caller owns every input and every
//! output; this side reads inputs, writes into caller-allocated structs and
//! [`buffer::Buffer`]s, and allocates nothing for the caller to free. No
//! standard library object, exception or pointer to Rust memory crosses it.

mod animation;
mod animation_sample;
mod animation_types;
mod asset_cache;
mod atmosphere;
mod audio;
mod audio_clip;
mod audio_device;
mod audio_types;
mod audio_world;
mod authoring;
mod authoring_edit;
mod authoring_session;
mod bodies;
mod buffer;
mod call;
mod components;
mod document;
mod document_layout;
mod engine_loop;
mod entities;
mod frame_assembly;
mod grid;
mod image;
mod input;
mod math;
mod physics;
mod physics_types;
mod platform;
mod profile;
mod profile_wire;
mod project;
mod realize;
mod registry;
mod render;
mod render_frame;
mod runtime;
mod runtime_driver;
mod scene_math;
mod status;
mod ui;
mod ui_wire;
mod vox;
mod vox_layout;
mod window;
mod window_process;
mod window_types;
mod wire;
