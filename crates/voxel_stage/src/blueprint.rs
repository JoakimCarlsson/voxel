//! Voxel body blueprints: everything a voxel body derives from its voxels,
//! built ahead of the body on any thread, so that creating the body moves
//! buffers in and reads no voxel.

use voxel_grid::{Dims, Grid, Material};
use voxel_math::{Transform, Vec3};
use voxel_physics::shape::Cuboid;
use voxel_render::frame::{GridDims, grid_occupancy};
use voxel_scene::{Config, GridView, build_colliders};
use voxel_slot::Handle;

use crate::destruction::voxel_shape;
use crate::error::StageError;
use crate::records::{GridEntry, VoxelBodyConfig};
use crate::stage::Stage;

/// The voxels and palette of a voxel body with everything the engine derives
/// from them: the collision shape the physics step would build and the
/// occupancy words the renderer would build when it first draws the grid.
///
/// A blueprint belongs to no scene and is [`Send`]: build it on a worker
/// thread, then hand it to [`Stage::create_voxel_body_from_blueprint_at`] on
/// the thread that owns the scene. What it holds is a function of the extent,
/// the palette and the voxels alone, so a body made from it simulates exactly
/// as one filled through `set_palette` and `set_cells`, whenever and wherever
/// the blueprint was built.
#[derive(Clone, Debug)]
pub struct VoxelBodyBlueprint {
    /// The grid, at the identity pose.
    grid: Grid,
    /// The collision shape of the grid; none when no voxel is solid.
    shape: Option<Cuboid>,
    /// The occupancy words of the voxels.
    occupancy: Vec<u32>,
}

impl VoxelBodyBlueprint {
    /// Builds the blueprint of a body of `dims` with a palette of 256
    /// materials and one palette id per voxel, x fastest, then y, then z. The
    /// voxels are taken, not copied. This is where every voxel is read; it
    /// touches no scene and may run on any thread.
    ///
    /// # Errors
    ///
    /// When an extent is outside what a grid holds, the palette is not 256
    /// entries or the count of voxels differs from the volume.
    pub fn build(dims: Dims, palette: &[Material], cells: Vec<u8>) -> Result<Self, StageError> {
        let grid = Grid::from_cells(dims, Vec3::ZERO, palette, cells).map_err(|error| {
            StageError::new(format!("cannot build a voxel body blueprint: {error:?}"))
        })?;
        let shape = voxel_shape(build_colliders(&GridView {
            dims,
            version: grid.version(),
            cells: grid.cells(),
            palette: grid.palette(),
        }));
        let occupancy = grid_occupancy(
            GridDims {
                x: dims.x,
                y: dims.y,
                z: dims.z,
            },
            grid.cells(),
        );
        Ok(Self {
            grid,
            shape,
            occupancy,
        })
    }

    /// Sums the mass, centre of mass and inertia of the voxels now, which a
    /// dynamic body needs in its first physics step and a static one never
    /// does. Call it on the building thread for a blueprint meant for a
    /// [`voxel_scene::BodyKind::Dynamic`] body; without it the first step
    /// sums them, to the same values.
    #[must_use]
    pub fn with_mass(self) -> Self {
        if let Some(voxels) = self.shape.as_ref().and_then(|shape| shape.voxels.as_ref()) {
            voxels.mass();
        }
        self
    }

    /// The extent of the body's grid.
    pub const fn dims(&self) -> Dims {
        self.grid.dims()
    }

    /// The palette id of every voxel, x fastest, then y, then z.
    pub fn cells(&self) -> &[u8] {
        self.grid.cells()
    }

    /// The palette.
    pub fn palette(&self) -> &[Material] {
        self.grid.palette()
    }

    /// The grid with its occupancy words, and the collision shape.
    pub(crate) fn into_parts(self) -> (GridEntry, Option<Cuboid>) {
        (
            GridEntry::with_occupancy(self.grid, self.occupancy),
            self.shape,
        )
    }
}

impl Stage {
    /// Fails unless a configuration names the extent of a blueprint.
    fn require_blueprint_dims(
        config: &VoxelBodyConfig,
        blueprint: &VoxelBodyBlueprint,
    ) -> Result<(), StageError> {
        if config.dims == blueprint.dims() {
            return Ok(());
        }
        Err(StageError::new(format!(
            "the voxel body is configured as {:?} but its blueprint is {:?}",
            config.dims,
            blueprint.dims()
        )))
    }

    /// Creates a voxel body on an entity from a blueprint: the body
    /// [`Stage::create_voxel_body`] makes, already holding the blueprint's
    /// palette, voxels and collision shape. The blueprint's buffers are moved
    /// in, so the cost does not grow with the count of voxels, the next
    /// physics step has no collider to build for it and the renderer no
    /// occupancy. `config.dims` must be the blueprint's extent.
    ///
    /// # Errors
    ///
    /// When the entity is not live or has a voxel body, grid, rigid body or
    /// static body, or `config.dims` differs from the blueprint's extent.
    pub fn create_voxel_body_from_blueprint(
        &mut self,
        entity: Handle,
        config: VoxelBodyConfig,
        blueprint: VoxelBodyBlueprint,
    ) -> Result<Handle, StageError> {
        self.require_voxel_body_slots(entity)?;
        Self::require_blueprint_dims(&config, &blueprint)?;
        let (entry, shape) = blueprint.into_parts();
        Ok(self.insert_voxel_body(entity, config, entry, Some(shape)))
    }

    /// Creates a voxel body from a blueprint on a new entity at a pose. See
    /// [`Stage::create_voxel_body_from_blueprint`].
    ///
    /// # Errors
    ///
    /// When `config.dims` differs from the blueprint's extent; no entity is
    /// made then.
    pub fn create_voxel_body_from_blueprint_at(
        &mut self,
        config: VoxelBodyConfig,
        blueprint: VoxelBodyBlueprint,
        transform: Transform,
    ) -> Result<Handle, StageError> {
        Self::require_blueprint_dims(&config, &blueprint)?;
        let name = format!("VoxelBody{}", self.components.next_name());
        let entity = self.create_entity(Config {
            name,
            transform,
            parent: Handle::default(),
            active: true,
        })?;
        self.create_voxel_body_from_blueprint(entity, config, blueprint)
    }
}
