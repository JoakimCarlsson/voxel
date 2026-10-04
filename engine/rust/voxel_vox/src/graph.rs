//! The nodes of a `.vox` scene graph and the chunks that carry them.

use std::collections::{HashMap, HashSet};

use crate::bytes::Reader;
use crate::error::Error;
use crate::math::{Basis, Vec3};
use crate::pose;

/// A transform node: its name, child node, and the rotation and translation of
/// its first frame.
pub(crate) struct TransformNode {
    /// The `_name` attribute, empty when absent.
    pub(crate) name: Vec<u8>,
    /// The id of the group or shape node it places.
    pub(crate) child: i32,
    /// The rotation in vox axes.
    pub(crate) rotation: Basis,
    /// The translation in voxels, in vox axes.
    pub(crate) translation: Vec3,
}

/// The scene graph nodes by id, with the order transforms were read in and the
/// ids that other nodes reference.
#[derive(Default)]
pub(crate) struct Graph {
    /// The transform nodes by id.
    pub(crate) transforms: HashMap<i32, TransformNode>,
    /// The child transform ids of each group node, by id.
    pub(crate) groups: HashMap<i32, Vec<i32>>,
    /// The model indices of each shape node, by id.
    pub(crate) shapes: HashMap<i32, Vec<i32>>,
    /// Transform ids in file order.
    transform_order: Vec<i32>,
    /// Ids that a transform or group refers to.
    referenced: HashSet<i32>,
}

impl Graph {
    /// The first transform in file order that nothing refers to. The caller
    /// decides whether its id is usable as a root.
    pub(crate) fn root(&self) -> Option<i32> {
        self.transform_order
            .iter()
            .copied()
            .find(|id| !self.referenced.contains(id))
    }

    /// Reads an `nTRN` chunk, using the first frame only. A node id seen again
    /// keeps its first definition, as in the C++ reader.
    pub(crate) fn read_transform(&mut self, content: &mut Reader) -> Result<(), Error> {
        let id = content.i32()?;
        let attributes = content.dict()?;
        let child = content.i32()?;
        content.i32()?;
        content.i32()?;
        let frames = content.i32()?;
        if frames <= 0 {
            return Err(Error::NoFrames);
        }
        let mut rotation = pose::rotation_from_byte(pose::IDENTITY_ROTATION_BYTE)?;
        let mut translation = Vec3::default();
        for frame in 0..frames {
            let frame_attributes = content.dict()?;
            if frame != 0 {
                continue;
            }
            rotation = match frame_attributes.get("_r") {
                Some(packed) => pose::rotation_from_byte(pose::parse_rotation_byte(packed)?)?,
                None => rotation,
            };
            if let Some(text) = frame_attributes.get("_t") {
                translation = pose::parse_translation(text)?;
            }
        }
        self.referenced.insert(child);
        self.transform_order.push(id);
        self.transforms.entry(id).or_insert_with(|| TransformNode {
            name: attributes.get("_name").unwrap_or_default().to_vec(),
            child,
            rotation,
            translation,
        });
        Ok(())
    }

    /// Reads an `nGRP` chunk.
    pub(crate) fn read_group(&mut self, content: &mut Reader) -> Result<(), Error> {
        let id = content.i32()?;
        content.dict()?;
        let count = content.i32()?;
        if count < 0 {
            return Err(Error::NegativeChildCount);
        }
        let mut children = Vec::new();
        for _ in 0..count {
            let child = content.i32()?;
            children.push(child);
            self.referenced.insert(child);
        }
        self.groups.entry(id).or_insert(children);
        Ok(())
    }

    /// Reads an `nSHP` chunk.
    pub(crate) fn read_shape(&mut self, content: &mut Reader) -> Result<(), Error> {
        let id = content.i32()?;
        content.dict()?;
        let count = content.i32()?;
        if count <= 0 {
            return Err(Error::NoModels);
        }
        let mut models = Vec::new();
        for _ in 0..count {
            models.push(content.i32()?);
            content.dict()?;
        }
        self.shapes.entry(id).or_insert(models);
        Ok(())
    }
}
