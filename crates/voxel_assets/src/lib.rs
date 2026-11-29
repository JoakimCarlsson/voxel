//! The typed asset library: vox models with their materials, prefabs, clips,
//! particle effects and audio resources, loaded over the project's asset cache.
//!
//! The library keeps the loaded value of each kind in the slot that
//! `voxel_project::AssetCache` hands out for its path, so the bookkeeping of
//! what is cached stays in one place. Nothing here knows a window or a graphics
//! device. The palette bands and the default materials live in `voxel_grid`.
//!
//! Modules:
//!
//! - `vox`: the parsed vox file, its palette and painting a grid
//! - `library`: [`AssetLibrary`], the stores over the cache bookkeeping
//! - `audio`: decoding and streaming audio files, from disk or the asset pack

mod audio;
mod library;
mod store;
mod vox;

pub use audio::AssetStreamOpener;
pub use library::{AssetLibrary, ParticleEvent, ParticleHook};
pub use vox::{VoxModel, VoxObject, VoxPlacement, local_bounds};
