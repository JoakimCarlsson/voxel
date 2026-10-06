//! Parses MagicaVoxel `.vox` bytes into the objects, placements and palette
//! changes the engine builds its `VoxModel` from.
//!
//! The crate owns parsing and the conversion from vox axes to engine axes. File
//! input and output and every engine object stay with the caller; the only
//! entry points are the readers, which fill buffers the caller allocated.

mod bytes;
mod error;
mod graph;
mod model;
mod number;
mod palette;
mod pose;
mod reader;
mod walk;

pub use error::{Error, Kind};
pub use model::{Dims, MaterialFields, MaterialPatch, Model, Object, Placement};
pub use reader::read;
