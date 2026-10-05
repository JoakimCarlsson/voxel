//! Loading and saving the text documents that live beside a `.meta` identity:
//! animation clips and particle effects.

use std::path::Path;

use crate::output::{Failure, OpResult, Shape};
use voxel_document::{
    AssetMeta, AudioPolicy, Guid, ensure_asset_meta, load_asset_meta, read_text_file, replace_file,
    save_asset_meta,
};

/// Reads a document's text together with the identity of its sidecar, which is
/// unset when the file has none.
pub fn load_asset_text(path: &Path) -> Result<(String, Guid), String> {
    let text = read_text_file(path)?;
    let identity = load_asset_meta(path)?.map_or(Guid::NONE, |meta| meta.id);
    Ok((text, identity))
}

/// Replaces a document's file, keeping a backup of the old one, and writes the
/// sidecar for `identity`, creating a fresh identity when it is unset; returns
/// the identity stored.
pub fn save_asset_text(
    path: &Path,
    text: &str,
    identity: Guid,
    backup_directory: &Path,
) -> Result<Guid, String> {
    replace_file(path, text.as_bytes(), Some(backup_directory))?;
    if identity.valid() {
        save_asset_meta(
            path,
            &AssetMeta {
                id: identity,
                audio_policy: AudioPolicy::Automatic,
            },
            false,
        )?;
        return Ok(identity);
    }
    Ok(ensure_asset_meta(path, false)?.id)
}

/// The result of a command that failed after it began reporting fields: the
/// failure with the field layout, which prints as `null` in JSON.
pub fn failed_fields(failure: Failure) -> OpResult {
    OpResult {
        shape: Shape::Fields,
        failure: Some(failure),
        ..OpResult::default()
    }
}
