//! Parses MagicaVoxel `.vox` bytes into the objects, placements and palette
//! changes the C++ engine builds its `VoxModel` from.
//!
//! The crate owns parsing and the conversion from vox axes to engine axes. File
//! input and output and every C++ object stay on the C++ side; the only
//! crossing is [`ffi`], which fills buffers the caller allocated.

mod bytes;
mod encode;
mod error;
mod ffi;
mod graph;
mod math;
mod model;
mod number;
mod palette;
mod pose;
mod reader;
mod walk;

pub use error::{Error, Kind};
pub use model::{Dims, MaterialFields, MaterialPatch, Model, Object, Placement};
pub use reader::read;
