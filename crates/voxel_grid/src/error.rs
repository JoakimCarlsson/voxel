//! The ways a grid operation is refused.

/// Why a grid operation was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// A dimension is outside `[1, 256]`.
    DimensionOutOfRange,
    /// A coordinate is outside the grid.
    CoordinateOutsideGrid,
    /// A box reaches outside the grid.
    BoxOutsideGrid,
    /// A box has a maximum below its minimum.
    BoxInverted,
    /// The number of cells differs from the grid volume.
    CellCountMismatch,
    /// The palette does not have exactly 256 entries.
    PaletteSizeMismatch,
}
