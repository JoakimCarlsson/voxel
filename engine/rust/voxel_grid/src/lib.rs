//! Dense voxel grid storage and voxel destruction.
//!
//! A [`Grid`] holds palette-indexed cells, a pose and a palette, each with the
//! version the renderer and the collider builder compare. Destruction turns
//! impacts into per-cell stress ([`Damage`]), decides which cells fail and which
//! groups of cells stay connected ([`Fracture`]), and cuts the groups out as
//! grids of their own. It knows nothing of bodies, entities or the physics step:
//! the caller applies what it reports.

mod damage;
mod error;
mod fracture;
mod grid;
mod material;

pub use damage::{Damage, ImpactParams};
pub use error::Error;
pub use fracture::{Component, FailedCell, Fracture, Group};
pub use grid::{CellBox, Coord, Dims, Grid, MAX_DIM, PALETTE_SIZE, VOXEL_SIZE_METERS};
pub use material::{Color, Material};
