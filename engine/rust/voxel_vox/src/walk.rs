//! The depth-first walk of the scene graph that emits objects and placements.

use std::collections::HashMap;

use crate::error::Error;
use crate::graph::{Graph, TransformNode};
use crate::math::{Basis, Vec3};
use crate::model::{Dims, Object, Placement};
use crate::pose::{VOXEL_SIZE_METERS, placement_transform};

/// The deepest nesting the walk accepts.
const MAX_DEPTH: usize = 256;

/// A model as stored in the file, in vox axes and cell order.
pub(crate) struct RawModel {
    /// The extent in vox axes.
    pub(crate) dims: Dims,
    /// One material id per voxel, x fastest, then y, then z.
    pub(crate) cells: Vec<u8>,
}

/// An accumulated vox rotation and translation.
#[derive(Clone, Copy)]
struct Pose {
    /// The rotation in vox axes.
    rotation: Basis,
    /// The translation in voxels.
    translation: Vec3,
}

/// A graph node to visit with its parent placement and nesting depth.
#[derive(Clone, Copy)]
struct Visit {
    /// The transform node id.
    node: i32,
    /// The index of the parent placement, or `-1`.
    parent: i32,
    /// How deep the node is nested.
    depth: usize,
}

/// The index of a cell of `dims`, x fastest, then y, then z.
fn cell_index(dims: Dims, x: u32, y: u32, z: u32) -> usize {
    x as usize + dims.x as usize * (y as usize + dims.y as usize * z as usize)
}

/// Converts a raw model into an engine object: vox Y and Z swap and X is
/// optionally mirrored.
fn engine_object(name: &[u8], mirrored: bool, raw: &RawModel) -> Object {
    let vox = raw.dims;
    let dims = Dims {
        x: vox.x,
        y: vox.z,
        z: vox.y,
    };
    let mut cells = vec![0; raw.cells.len()];
    for z in 0..vox.z {
        for y in 0..vox.y {
            for x in 0..vox.x {
                let target_x = if mirrored { vox.x - 1 - x } else { x };
                let target = cell_index(dims, target_x, z, vox.y - 1 - y);
                if let (Some(cell), Some(&material)) = (
                    cells.get_mut(target),
                    raw.cells.get(cell_index(vox, x, y, z)),
                ) {
                    *cell = material;
                }
            }
        }
    }
    Object {
        name: name.to_vec(),
        dims,
        cells,
    }
}

/// Walks a graph over its raw models, appending to the objects and
/// placements.
pub(crate) struct Walker<'a> {
    /// The graph being walked.
    graph: &'a Graph,
    /// The models the shapes refer to.
    models: &'a [RawModel],
    /// The objects emitted so far.
    pub(crate) objects: Vec<Object>,
    /// The placements emitted so far.
    pub(crate) placements: Vec<Placement>,
    /// The object made for a model and mirroring, by `model * 2 + mirrored`.
    object_by_model: HashMap<usize, usize>,
}

impl<'a> Walker<'a> {
    /// Creates a walker with nothing emitted.
    pub(crate) fn new(graph: &'a Graph, models: &'a [RawModel]) -> Self {
        Self {
            graph,
            models,
            objects: Vec::new(),
            placements: Vec::new(),
            object_by_model: HashMap::new(),
        }
    }

    /// Walks from a root transform node.
    pub(crate) fn walk_from(&mut self, root: i32) -> Result<(), Error> {
        let pose = Pose {
            rotation: Basis::IDENTITY,
            translation: Vec3::default(),
        };
        self.visit(
            Visit {
                node: root,
                parent: -1,
                depth: 0,
            },
            pose,
        )
    }

    /// The index the next placement will have.
    fn next_placement(&self) -> Result<i32, Error> {
        i32::try_from(self.placements.len()).map_err(|_| Error::OutputTooLarge)
    }

    /// Visits a transform node: a shape emits a placement, a group emits one and
    /// recurses into its children.
    fn visit(&mut self, visit: Visit, parent_pose: Pose) -> Result<(), Error> {
        if visit.depth > MAX_DEPTH {
            return Err(Error::TooDeep);
        }
        let graph = self.graph;
        let Some(node) = graph.transforms.get(&visit.node) else {
            return Ok(());
        };
        let pose = Pose {
            rotation: parent_pose.rotation.compose(&node.rotation),
            translation: parent_pose.translation + parent_pose.rotation.apply(node.translation),
        };
        if let Some(models) = graph.shapes.get(&node.child) {
            return self.emit_shape(node, models, visit.parent, pose);
        }
        let Some(children) = graph.groups.get(&node.child) else {
            return Ok(());
        };
        let index = self.next_placement()?;
        self.placements.push(Placement {
            name: node.name.clone(),
            transform: placement_transform(&pose.rotation, pose.translation, None),
            parent: visit.parent,
            object: -1,
        });
        for &child in children {
            self.visit(
                Visit {
                    node: child,
                    parent: index,
                    depth: visit.depth + 1,
                },
                pose,
            )?;
        }
        Ok(())
    }

    /// Emits the placement of a shape, mirroring its object when the pose has a
    /// negative determinant.
    fn emit_shape(
        &mut self,
        node: &TransformNode,
        models: &[i32],
        parent: i32,
        pose: Pose,
    ) -> Result<(), Error> {
        let model = models
            .first()
            .and_then(|&model| usize::try_from(model).ok())
            .filter(|&model| model < self.models.len())
            .ok_or(Error::MissingModel)?;
        let raw = self.models.get(model).ok_or(Error::MissingModel)?;
        let mut transform = placement_transform(&pose.rotation, pose.translation, Some(raw.dims));
        let mirrored = transform.basis.determinant() < 0.0;
        if mirrored {
            let span = raw.dims.x as f32 * VOXEL_SIZE_METERS;
            transform.origin = transform.origin + transform.basis.x * span;
            transform.basis.x = -transform.basis.x;
        }
        let object = self.object_for(model, &node.name, mirrored, raw)?;
        self.placements.push(Placement {
            name: node.name.clone(),
            transform,
            parent,
            object,
        });
        Ok(())
    }

    /// The object for a model and mirroring, made on first use.
    fn object_for(
        &mut self,
        model: usize,
        name: &[u8],
        mirrored: bool,
        raw: &RawModel,
    ) -> Result<i32, Error> {
        let key = model * 2 + usize::from(mirrored);
        if let Some(&known) = self.object_by_model.get(&key)
            && self
                .objects
                .get(known)
                .is_some_and(|object| object.name == name)
        {
            return i32::try_from(known).map_err(|_| Error::OutputTooLarge);
        }
        let index = self.objects.len();
        self.objects.push(engine_object(name, mirrored, raw));
        self.object_by_model.entry(key).or_insert(index);
        i32::try_from(index).map_err(|_| Error::OutputTooLarge)
    }

    /// Adds one unnamed object per model, each placed at the origin, for a file
    /// whose scene graph produced no objects.
    pub(crate) fn add_standalone(&mut self) -> Result<(), Error> {
        for raw in self.models {
            let object = i32::try_from(self.objects.len()).map_err(|_| Error::OutputTooLarge)?;
            self.placements.push(Placement {
                name: Vec::new(),
                transform: placement_transform(&Basis::IDENTITY, Vec3::default(), Some(raw.dims)),
                parent: -1,
                object,
            });
            self.objects.push(engine_object(b"", false, raw));
        }
        Ok(())
    }
}
