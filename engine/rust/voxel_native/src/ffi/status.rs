//! The status codes the fallible calls return.

use voxel_vox::Kind;

/// The outcome of [`voxel_vox_parse`], mirrored by `VoxelVoxStatus` in C++.
#[repr(i32)]
#[derive(Clone, Copy)]
pub(super) enum Status {
    /// The model was parsed and written to the output.
    Ok = 0,
    /// The output buffer is too small; its `length` is the size needed.
    BufferTooSmall = 1,
    /// The caller should throw `std::runtime_error`.
    Runtime = 2,
    /// The caller should throw `std::invalid_argument`.
    InvalidArgument = 3,
    /// The caller should throw `std::out_of_range`.
    OutOfRange = 4,
    /// A caller bug or an internal failure; the caller should throw
    /// `std::runtime_error`.
    Internal = 5,
    /// The asset is not cached; the caller loads it.
    Missing = 6,
}

impl From<Kind> for Status {
    /// Maps a failure class to its status.
    fn from(kind: Kind) -> Self {
        match kind {
            Kind::Runtime => Self::Runtime,
            Kind::InvalidArgument => Self::InvalidArgument,
            Kind::OutOfRange => Self::OutOfRange,
        }
    }
}
