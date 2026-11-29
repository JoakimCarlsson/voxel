//! A parsed `.vox` file as the engine uses it: objects, placements and a
//! 256-entry palette of materials.

use std::path::Path;

use voxel_grid::{Dims, Grid, Material, PALETTE_SIZE, VOXEL_SIZE_METERS, default_material};
use voxel_math::{Aabb, Transform, Vec3};
use voxel_vox::{MaterialFields, MaterialPatch};

/// One named voxel model of a vox file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VoxObject {
    /// The `_name` of the transform node above the shape; may be empty.
    pub name: String,
    /// The extent in cells.
    pub dims: Dims,
    /// One material id per cell, x fastest, then y, then z.
    pub cells: Vec<u8>,
}

/// A placed instance of an object in the vox scene graph, or a group when
/// `object` is negative.
#[derive(Clone, Debug, PartialEq)]
pub struct VoxPlacement {
    /// The `_name` of the transform node; may be empty.
    pub name: String,
    /// The absolute pose in meters.
    pub transform: Transform,
    /// The index of the parent placement, or `-1` for a root.
    pub parent: i32,
    /// The index of the object, or `-1` for a group.
    pub object: i32,
}

/// A parsed vox file: objects, placements and palette.
#[derive(Clone, Debug, PartialEq)]
pub struct VoxModel {
    /// The objects in file order.
    objects: Vec<VoxObject>,
    /// The placements in file order.
    placements: Vec<VoxPlacement>,
    /// The palette, always [`PALETTE_SIZE`] entries.
    palette: Vec<Material>,
}

impl Default for VoxModel {
    /// A model without objects whose palette holds the band defaults.
    fn default() -> Self {
        Self {
            objects: Vec::new(),
            placements: Vec::new(),
            palette: band_defaults(),
        }
    }
}

/// The palette every model starts from: each id's band default.
fn band_defaults() -> Vec<Material> {
    (0..=u8::MAX).map(default_material).collect()
}

/// Applies the property changes of a `MATL` chunk to a material.
fn apply_fields(material: &mut Material, fields: &MaterialFields) {
    if let Some(metallic) = fields.metallic {
        material.metallic = metallic;
    }
    if let Some(roughness) = fields.roughness {
        material.roughness = roughness;
    }
    if let Some(transmission) = fields.transmission {
        material.transmission = transmission;
    }
    if let Some(emissive) = fields.emissive {
        material.emissive = emissive;
    }
}

/// Applies the parser's colours and material patches to the band defaults.
fn synthesize_palette(
    colors: &[[f32; 3]],
    patches: &[MaterialPatch],
) -> Result<Vec<Material>, String> {
    if colors.len() + 1 > PALETTE_SIZE {
        return Err("vox parser returned too many colours".to_owned());
    }
    let mut palette = band_defaults();
    for (entry, color) in colors.iter().enumerate() {
        if let Some(material) = palette.get_mut(entry + 1) {
            material.color = voxel_grid::Color {
                r: color[0],
                g: color[1],
                b: color[2],
            };
        }
    }
    for patch in patches {
        if let Some(material) = palette.get_mut(usize::from(patch.index)) {
            apply_fields(material, &patch.fields);
        }
    }
    Ok(palette)
}

impl VoxModel {
    /// Builds a model from objects and placements with the band-default palette.
    pub fn new(objects: Vec<VoxObject>, placements: Vec<VoxPlacement>) -> Self {
        Self {
            objects,
            placements,
            palette: band_defaults(),
        }
    }

    /// Builds a model from what the parser reports, synthesising the palette
    /// from the band defaults, the colours and the material patches.
    ///
    /// # Errors
    ///
    /// A description when the parser reported more colours than the palette holds.
    pub fn from_parsed(parsed: voxel_vox::Model) -> Result<Self, String> {
        let palette = synthesize_palette(&parsed.colors, &parsed.patches)?;
        let objects = parsed
            .objects
            .into_iter()
            .map(|object| VoxObject {
                name: String::from_utf8_lossy(&object.name).into_owned(),
                dims: Dims {
                    x: object.dims.x,
                    y: object.dims.y,
                    z: object.dims.z,
                },
                cells: object.cells,
            })
            .collect();
        let placements = parsed
            .placements
            .into_iter()
            .map(|placement| VoxPlacement {
                name: String::from_utf8_lossy(&placement.name).into_owned(),
                transform: placement.transform,
                parent: placement.parent,
                object: placement.object,
            })
            .collect();
        Ok(Self {
            objects,
            placements,
            palette,
        })
    }

    /// Parses vox file contents.
    ///
    /// # Errors
    ///
    /// A description when the bytes are not an acceptable vox file.
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        let parsed = voxel_vox::read(bytes).map_err(|error| error.message().to_owned())?;
        Self::from_parsed(parsed)
    }

    /// Reads and parses a vox file, from the mounted asset pack when the path
    /// lies below it.
    ///
    /// # Errors
    ///
    /// A description when the file cannot be read or parsed.
    pub fn load(path: &Path) -> Result<Self, String> {
        let bytes = voxel_document::read_file(path)
            .map_err(|_| format!("could not read vox file {}", path.display()))?;
        Self::read(&bytes)
    }

    /// Replaces the palette entry of an id.
    pub fn set_material(&mut self, id: u8, material: Material) {
        if let Some(entry) = self.palette.get_mut(usize::from(id)) {
            *entry = material;
        }
    }

    /// The objects in file order.
    pub fn objects(&self) -> &[VoxObject] {
        &self.objects
    }

    /// The first object with a name.
    pub fn find_object(&self, name: &str) -> Option<&VoxObject> {
        self.objects.iter().find(|object| object.name == name)
    }

    /// The placements in file order.
    pub fn placements(&self) -> &[VoxPlacement] {
        &self.placements
    }

    /// The palette, [`PALETTE_SIZE`] entries.
    pub fn palette(&self) -> &[Material] {
        &self.palette
    }

    /// Creates a grid for an object and paints it: the model's palette and the
    /// object's cells.
    ///
    /// # Errors
    ///
    /// A description when the object's extent is outside what a grid holds.
    pub fn new_grid(&self, object: &VoxObject, origin: Vec3) -> Result<Grid, String> {
        let mut grid = Grid::new(object.dims, origin, &self.palette)
            .map_err(|error| format!("cannot create a voxel grid: {error:?}"))?;
        self.paint(&mut grid, object)?;
        Ok(grid)
    }

    /// Copies the model's palette and an object's cells into a grid of the
    /// object's extent.
    ///
    /// # Errors
    ///
    /// A description when the grid's cell count differs from the object's.
    pub fn paint(&self, grid: &mut Grid, object: &VoxObject) -> Result<(), String> {
        grid.set_palette(&self.palette)
            .map_err(|error| format!("cannot paint the palette: {error:?}"))?;
        grid.set_cells(&object.cells)
            .map_err(|error| format!("cannot paint the cells: {error:?}"))
    }
}

/// The box an object occupies in its own space, from the origin by its extent
/// in meters.
pub fn local_bounds(object: &VoxObject) -> Aabb {
    let size = VOXEL_SIZE_METERS;
    Aabb::new(
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(
            object.dims.x as f32 * size,
            object.dims.y as f32 * size,
            object.dims.z as f32 * size,
        ),
    )
}
