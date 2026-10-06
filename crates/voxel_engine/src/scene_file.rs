//! Reading a scene file from a project.

use std::path::Path;

use voxel_document::{SceneAsset, load_asset_meta, read_scene_text, read_text_file};

use crate::error::{EngineError, EngineResult};

/// Reads a scene file; its identity comes from the sidecar, and is unset when
/// there is none.
///
/// # Errors
///
/// When the file cannot be read, is not a scene or its sidecar is malformed.
pub fn load_scene(path: &Path) -> EngineResult<SceneAsset> {
    let text = read_text_file(path).map_err(EngineError::from)?;
    let mut asset = read_scene_text(&text).map_err(EngineError::from)?;
    if let Some(meta) = load_asset_meta(path).map_err(EngineError::from)? {
        asset.id = meta.id;
    }
    Ok(asset)
}
