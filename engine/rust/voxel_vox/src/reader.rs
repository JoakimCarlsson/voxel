//! Parsing the chunks of a `.vox` file.

use crate::bytes::{Dict, Reader};
use crate::error::Error;
use crate::graph::Graph;
use crate::model::{Dims, Model};
use crate::palette::{material_patch, read_colors};
use crate::walk::{RawModel, Walker};

/// The `.vox` format versions that are read.
const SUPPORTED_VERSIONS: [u32; 2] = [150, 200];

/// The largest extent of a model along one axis.
const MAX_DIM: u32 = 256;

/// The size of a chunk header: the id and the two byte counts.
const CHUNK_HEADER_BYTES: usize = 12;

/// Reads the model of a `.vox` file's bytes.
///
/// # Errors
///
/// Fails when the bytes are not a supported `.vox` file, end inside a chunk, or
/// describe a model or scene graph that is invalid.
pub fn read(bytes: &[u8]) -> Result<Model, Error> {
    let mut reader = Reader::new(bytes);
    if reader.take(4)? != b"VOX " {
        return Err(Error::NotVox);
    }
    if !SUPPORTED_VERSIONS.contains(&reader.u32()?) {
        return Err(Error::UnsupportedVersion);
    }
    if reader.take(4)? != b"MAIN" {
        return Err(Error::MissingMain);
    }
    let own_bytes = reader.length()?;
    reader.skip(own_bytes)?;
    let children_bytes = reader.length()?;
    let mut children = Reader::new(reader.take(children_bytes)?);

    let mut models = Vec::new();
    let mut graph = Graph::default();
    let mut colors = Vec::new();
    let mut materials: Vec<(i32, Dict)> = Vec::new();
    let mut pending_dims: Option<Dims> = None;

    while children.remaining() >= CHUNK_HEADER_BYTES {
        let name = children.take(4)?;
        let content_bytes = children.length()?;
        let nested_bytes = children.length()?;
        let mut content = Reader::new(children.take(content_bytes)?);
        children.skip(nested_bytes)?;
        match name {
            b"SIZE" => pending_dims = Some(read_size(&mut content)?),
            b"XYZI" => {
                let dims = pending_dims.take().ok_or(Error::VoxelsWithoutSize)?;
                models.push(read_voxels(&mut content, dims)?);
            }
            b"TDCZ" => return Err(Error::Compressed),
            b"RGBA" => read_colors(&mut content, &mut colors)?,
            b"MATL" => {
                let id = content.i32()?;
                materials.push((id, content.dict()?));
            }
            b"nTRN" => graph.read_transform(&mut content)?,
            b"nGRP" => graph.read_group(&mut content)?,
            b"nSHP" => graph.read_shape(&mut content)?,
            _ => {}
        }
    }
    let patches = materials
        .iter()
        .filter_map(|(id, properties)| material_patch(*id, properties).transpose())
        .collect::<Result<Vec<_>, _>>()?;

    let mut walker = Walker::new(&graph, &models);
    if let Some(root) = graph.root().filter(|&root| root >= 0) {
        walker.walk_from(root)?;
    }
    if walker.objects.is_empty() {
        walker.add_standalone()?;
    }
    Ok(Model {
        colors,
        patches,
        objects: walker.objects,
        placements: walker.placements,
    })
}

/// Reads a `SIZE` chunk.
fn read_size(content: &mut Reader) -> Result<Dims, Error> {
    let dims = Dims {
        x: content.u32()?,
        y: content.u32()?,
        z: content.u32()?,
    };
    let valid = [dims.x, dims.y, dims.z]
        .iter()
        .all(|extent| (1..=MAX_DIM).contains(extent));
    if valid {
        Ok(dims)
    } else {
        Err(Error::InvalidDims)
    }
}

/// Reads an `XYZI` chunk into a model of the given extent.
fn read_voxels(content: &mut Reader, dims: Dims) -> Result<RawModel, Error> {
    let volume = dims.x as usize * dims.y as usize * dims.z as usize;
    let mut cells = vec![0; volume];
    let count = content.u32()?;
    for _ in 0..count {
        let x = u32::from(content.u8()?);
        let y = u32::from(content.u8()?);
        let z = u32::from(content.u8()?);
        let material = content.u8()?;
        if x >= dims.x || y >= dims.y || z >= dims.z {
            return Err(Error::VoxelOutOfBounds);
        }
        let index = x as usize + dims.x as usize * (y as usize + dims.y as usize * z as usize);
        *cells.get_mut(index).ok_or(Error::VoxelOutOfBounds)? = material;
    }
    Ok(RawModel { dims, cells })
}
