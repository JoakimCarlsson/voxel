//! The parsed form of a `.vox` file, in engine axes and engine units.

use crate::math::Transform;

/// A voxel extent along each axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dims {
    /// Cells along x.
    pub x: u32,
    /// Cells along y.
    pub y: u32,
    /// Cells along z.
    pub z: u32,
}

/// One named voxel model: its extent and one material id per cell, x fastest,
/// then y, then z.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Object {
    /// The `_name` of the transform node above the shape; may be empty.
    pub name: Vec<u8>,
    /// The extent in engine axes.
    pub dims: Dims,
    /// The material ids in engine layout.
    pub cells: Vec<u8>,
}

/// A placed instance of an object, or a group when `object` is `None`, with a
/// pose that is already accumulated down the scene graph.
#[derive(Clone, Debug, PartialEq)]
pub struct Placement {
    /// The `_name` of the transform node; may be empty.
    pub name: Vec<u8>,
    /// The absolute pose in meters.
    pub(crate) transform: Transform,
    /// The index of the parent placement, or `-1` for a root.
    pub parent: i32,
    /// The index of the object, or `-1` for a group.
    pub object: i32,
}

/// The material properties a `MATL` chunk sets; `None` leaves a property as it
/// was.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MaterialFields {
    /// The metallic factor.
    pub metallic: Option<f32>,
    /// The roughness.
    pub roughness: Option<f32>,
    /// The transmission.
    pub transmission: Option<f32>,
    /// The emissive strength.
    pub emissive: Option<f32>,
}

/// A `MATL` chunk applied to one palette entry.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaterialPatch {
    /// The palette index.
    pub index: u8,
    /// The properties it sets.
    pub fields: MaterialFields,
}

/// A parsed `.vox` file. The palette is reported as changes to apply to the
/// engine's band defaults, so the defaults stay defined in one place.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Model {
    /// Linear RGB colours of palette entries 1 and up, in order.
    pub colors: Vec<[f32; 3]>,
    /// Material changes in file order; later ones win.
    pub patches: Vec<MaterialPatch>,
    /// The objects in scene-graph order.
    pub objects: Vec<Object>,
    /// The placements in pre-order.
    pub placements: Vec<Placement>,
}
