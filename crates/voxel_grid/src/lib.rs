//! Dense voxel grid storage and voxel destruction.
//!
//! A [`Grid`] holds palette-indexed cells, a pose and a palette, each with the
//! version the renderer and the collider builder compare. Destruction turns
//! impacts into per-cell stress and holes into carved cells ([`Damage`]),
//! decides which cells fail and which groups of cells stay connected
//! ([`Fracture`]), and cuts the groups out as grids of their own. It knows
//! nothing of bodies, entities or the physics step: the caller applies what it
//! reports.

mod bands;
mod damage;
mod error;
mod flow;
mod fracture;
mod grid;
mod material;
mod spread;
mod structure;

pub use bands::{
    HARDNESS_UNBREAKABLE, MATERIAL_BANDS, MATERIAL_TYPE_COUNT, MaterialBand, MaterialType,
    default_material, material_band_first, material_hardness, material_is_solid, material_preset,
    material_type, material_type_name,
};
pub use damage::{
    Crush, Crushed, Damage, Hole, ImpactParams, MAXIMUM_CRUSH_REACH, MAXIMUM_HOLE_RADIUS,
    RIM_METERS,
};
pub use error::Error;
pub use fracture::{Component, FailedCell, Fracture, Group};
pub use grid::{CellBox, Coord, Dims, Grid, MAX_DIM, PALETTE_SIZE, VOXEL_SIZE_METERS, fewer_boxes};
pub use material::{Color, Material};
pub use spread::{Alone, Spread, each_mut, gather};
pub use structure::{
    BLOCK_LIMIT, Hold, Load, SAFETY, Settling, Severance, Size as StructureSize, Structure,
};
