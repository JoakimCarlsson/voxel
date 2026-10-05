//! Loading, parsing and saving documents.

use std::path::Path;

use voxel_document::{
    AssetMeta, AudioPolicy, Guid, SceneSettings, ensure_asset_meta, load_asset_meta,
    read_entity_text, read_scene_text, read_text_file, replace_file, save_asset_meta,
};

use crate::document::document::Document;
use crate::document::kind::{DocumentKind, document_kind_of};
use crate::document::state::DocumentState;

/// Loads a document from disk, choosing the kind from the extension; its asset
/// identity comes from the sidecar, unset when there is none.
pub fn load_document(path: &Path) -> Result<Document, String> {
    let kind = document_kind_of(path);
    let text = read_text_file(path)?;
    let id = load_asset_meta(path)?.map_or(Guid::NONE, |meta| meta.id);
    match kind {
        DocumentKind::Scene => {
            let mut asset = read_scene_text(&text)?;
            asset.id = id;
            Ok(Document::scene(path.to_path_buf(), asset))
        }
        DocumentKind::Prefab | DocumentKind::Ui => {
            let mut asset = read_entity_text(kind.format(), &text)?;
            asset.id = id;
            Ok(if kind == DocumentKind::Prefab {
                Document::prefab(path.to_path_buf(), asset)
            } else {
                Document::ui(path.to_path_buf(), asset)
            })
        }
    }
}

/// Parses document text of a given kind into editable state; kinds that carry
/// no settings take the fallback.
pub fn read_document_text(
    kind: DocumentKind,
    text: &str,
    fallback: &SceneSettings,
) -> Result<DocumentState, String> {
    match kind {
        DocumentKind::Scene => {
            let asset = read_scene_text(text)?;
            Ok(DocumentState {
                content: asset.content,
                settings: asset.settings,
            })
        }
        DocumentKind::Prefab | DocumentKind::Ui => {
            let asset = read_entity_text(kind.format(), text)?;
            Ok(DocumentState {
                content: asset.content,
                settings: fallback.clone(),
            })
        }
    }
}

/// Writes a document to a file in the format of its kind, with its sidecar,
/// keeping a backup of an overwritten file in the backup directory when one is
/// given; returns the asset identity of the written file.
pub fn save_document_file(
    document: &Document,
    path: &Path,
    backup_directory: Option<&Path>,
) -> Result<Guid, String> {
    let backup = backup_directory.filter(|directory| !directory.as_os_str().is_empty());
    replace_file(path, document.text().as_bytes(), backup)?;
    if document.asset().valid() {
        save_asset_meta(
            path,
            &AssetMeta {
                id: document.asset(),
                audio_policy: AudioPolicy::Automatic,
            },
            false,
        )?;
        return Ok(document.asset());
    }
    Ok(ensure_asset_meta(path, false)?.id)
}
