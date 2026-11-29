//! The audio output device and the compressed audio decoders.
//!
//! This is the only crate that names an operating-system audio API or a
//! decoder library; `voxel_audio` stays headless. The device calls a render
//! closure on its audio thread, and the decoders turn FLAC, MP3, Ogg Vorbis
//! and WAV files into [`voxel_audio::Clip`]s and [`voxel_audio::Stream`]s.

pub mod decoder;
pub mod device;
pub mod world;

pub use decoder::{decode, open_stream, open_stream_span};
pub use device::{Output, Render, open};
pub use world::{AudioConfig, DecoderOpener, create_world, create_world_with};
