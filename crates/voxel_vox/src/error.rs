//! Why `.vox` bytes could not be read.

use std::fmt;

/// The C++ exception class a failure is reported as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// `std::runtime_error`.
    Runtime,
    /// `std::invalid_argument`.
    InvalidArgument,
    /// `std::out_of_range`.
    OutOfRange,
}

/// A `.vox` file that is truncated, malformed or not acceptable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The data ends inside a chunk.
    Truncated,
    /// The file does not start with the `VOX ` magic.
    NotVox,
    /// The format version is neither 150 nor 200.
    UnsupportedVersion,
    /// The first chunk is not `MAIN`.
    MissingMain,
    /// A `SIZE` chunk is outside `[1, 256]` on an axis.
    InvalidDims,
    /// An `XYZI` chunk follows no `SIZE` chunk.
    VoxelsWithoutSize,
    /// A voxel lies outside its model.
    VoxelOutOfBounds,
    /// The voxels are stored in a compressed `TDCZ` chunk.
    Compressed,
    /// A rotation byte does not encode a rotation.
    InvalidRotation,
    /// A translation is not three integers.
    InvalidTranslation,
    /// A transform node has no frames.
    NoFrames,
    /// A group node has a negative child count.
    NegativeChildCount,
    /// A shape node has no models.
    NoModels,
    /// The scene graph is nested beyond the limit.
    TooDeep,
    /// A shape references a model that does not exist.
    MissingModel,
    /// An attribute that must be a number is not.
    InvalidNumber,
    /// An attribute number does not fit its type.
    NumberOutOfRange,
    /// The parsed model is too large to encode for the caller.
    OutputTooLarge,
}

impl Error {
    /// The exception class the C++ reader reports this failure as.
    pub fn kind(self) -> Kind {
        match self {
            Self::InvalidDims | Self::InvalidNumber => Kind::InvalidArgument,
            Self::NumberOutOfRange => Kind::OutOfRange,
            _ => Kind::Runtime,
        }
    }

    /// The human readable description of the failure.
    pub fn message(self) -> &'static str {
        match self {
            Self::Truncated => "vox file ended in the middle of a chunk",
            Self::NotVox => "file is not a MagicaVoxel vox file",
            Self::UnsupportedVersion => "vox file version is neither 150 nor 200",
            Self::MissingMain => "vox file does not start with a MAIN chunk",
            Self::InvalidDims => "vox model dimensions must be within [1, 256] on every axis",
            Self::VoxelsWithoutSize => "vox XYZI chunk has no SIZE chunk",
            Self::VoxelOutOfBounds => "vox voxel lies outside the model dimensions",
            Self::Compressed => {
                "vox file stores voxels in a compressed TDCZ chunk instead of XYZI, which is not MagicaVoxel format"
            }
            Self::InvalidRotation => "vox rotation byte is not a valid rotation",
            Self::InvalidTranslation => "vox translation is not three integers",
            Self::NoFrames => "vox transform node has no frames",
            Self::NegativeChildCount => "vox group node has a negative child count",
            Self::NoModels => "vox shape node has no models",
            Self::TooDeep => "vox scene graph is nested too deeply",
            Self::MissingModel => "vox shape node references a missing model",
            Self::InvalidNumber => "vox attribute is not a number",
            Self::NumberOutOfRange => "vox attribute number is out of range",
            Self::OutputTooLarge => "vox model is too large to hand to the engine",
        }
    }
}

impl fmt::Display for Error {
    /// Writes [`Error::message`].
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.message())
    }
}

impl std::error::Error for Error {}
