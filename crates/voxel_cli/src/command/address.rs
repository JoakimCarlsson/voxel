//! Document addresses of the form `document#entity@instance`.

use std::path::{Path, PathBuf};

use voxel_authoring::document::DocumentKind;
use voxel_document::Guid;

use super::context::Context;
use super::paths::extension_text;
use crate::output::{ExitCode, Failure};

/// A parsed document address.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Address {
    /// The document path or asset identity text.
    pub document: String,
    /// The entity named after `#`, or unset.
    pub entity: Guid,
    /// The prefab instance named after `@`, or unset.
    pub instance: Guid,
}

impl Address {
    /// Whether the address names a document.
    pub fn has_document(&self) -> bool {
        !self.document.is_empty()
    }
}

/// Parses text of the form `document`, `document#entity` or `document@instance`;
/// `None` when the text is empty or an identity part is malformed.
pub fn parse_address(text: &str) -> Option<Address> {
    if text.is_empty() {
        return None;
    }
    let mut address = Address::default();
    let mut head = text;
    if let Some(at) = head.rfind('@') {
        address.instance = Guid::from_text(&head[at + 1..])?;
        head = &head[..at];
    }
    let Some(hash) = head.rfind('#') else {
        match Guid::from_text(head) {
            Some(whole) => address.entity = whole,
            None => address.document = head.to_owned(),
        }
        return Some(address);
    };
    address.document = head[..hash].to_owned();
    let entity = &head[hash + 1..];
    if entity.is_empty() {
        return Some(address);
    }
    address.entity = Guid::from_text(entity)?;
    Some(address)
}

/// Formats a document, an optional entity and an optional instance as one
/// address.
pub fn format_address(document: &str, entity: Guid, instance: Guid) -> String {
    let mut text = document.to_owned();
    if entity.valid() {
        text.push('#');
        text.push_str(&entity.to_text());
    }
    if instance.valid() {
        text.push('@');
        text.push_str(&instance.to_text());
    }
    text
}

/// A document resolved to a file inside the project.
#[derive(Clone, Debug)]
pub struct Located {
    /// The absolute path of the file.
    pub path: PathBuf,
    /// The path relative to the asset root, as addresses spell it.
    pub relative: String,
    /// The asset identity from the index, or unset.
    pub asset: Guid,
    /// The document kind the extension names.
    pub kind: DocumentKind,
}

/// Resolves a document path or asset identity to an existing scene, prefab or
/// interface file.
pub fn resolve_document(context: &mut Context, document: &str) -> Result<Located, Failure> {
    if document.is_empty() {
        return Err(Failure::new(
            ExitCode::Usage,
            "no_document",
            "This command needs a document",
        ));
    }
    let mut relative = document.to_owned();
    if let Some(asset) = Guid::from_text(document) {
        relative = context.assets().path_for(asset).to_owned();
        if relative.is_empty() {
            return Err(Failure::at(
                ExitCode::Usage,
                "unknown_asset",
                format!("No asset in this project has the identity {document}"),
                document,
            ));
        }
    }
    let path = context.absolute(Path::new(&relative));
    if !path.exists() {
        return Err(Failure::at(
            ExitCode::Usage,
            "no_such_document",
            format!("{relative} does not exist"),
            relative,
        ));
    }
    let kind = match extension_text(&path).as_str() {
        ".scene" => DocumentKind::Scene,
        ".prefab" => DocumentKind::Prefab,
        ".ui" => DocumentKind::Ui,
        _ => {
            return Err(Failure::at(
                ExitCode::Usage,
                "not_a_document",
                format!("{relative} is not a scene, a prefab or an interface"),
                relative,
            ));
        }
    };
    let asset = context.assets().id_for(&relative);
    Ok(Located {
        path,
        relative,
        asset,
        kind,
    })
}
