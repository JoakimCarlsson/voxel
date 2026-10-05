//! The kinds of document, the invalidation a change causes and the address of a
//! component.

use std::path::Path;

use voxel_document::{FormatKind, Guid};

/// The kinds of document the editor opens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DocumentKind {
    /// A `.scene` document.
    #[default]
    Scene,
    /// A `.prefab` document.
    Prefab,
    /// A `.ui` document.
    Ui,
}

/// How much of the realized scene a change invalidates: nothing, one node's
/// values, or the structure.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum DocumentChange {
    /// Nothing changed.
    #[default]
    None,
    /// The values of one node changed.
    Node,
    /// The structure changed.
    Structure,
}

/// One component of one entity: the unit every component-level edit addresses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ComponentTarget {
    /// The entity holding the component.
    pub entity: Guid,
    /// The component.
    pub component: Guid,
}

impl DocumentKind {
    /// The file format the kind is written in.
    pub const fn format(self) -> FormatKind {
        match self {
            Self::Scene => FormatKind::Scene,
            Self::Prefab => FormatKind::Prefab,
            Self::Ui => FormatKind::Ui,
        }
    }
}

/// The file extension, with its dot, used by a document kind.
pub const fn document_extension(kind: DocumentKind) -> &'static str {
    match kind {
        DocumentKind::Scene => ".scene",
        DocumentKind::Prefab => ".prefab",
        DocumentKind::Ui => ".ui",
    }
}

/// The human-readable name of a document kind.
pub const fn document_label(kind: DocumentKind) -> &'static str {
    match kind {
        DocumentKind::Scene => "Scene",
        DocumentKind::Prefab => "Prefab",
        DocumentKind::Ui => "Interface",
    }
}

/// Classifies a path by its extension; anything but `.prefab` and `.ui` is a
/// scene.
pub fn document_kind_of(path: &Path) -> DocumentKind {
    match path.extension().and_then(|extension| extension.to_str()) {
        Some("prefab") => DocumentKind::Prefab,
        Some("ui") => DocumentKind::Ui,
        _ => DocumentKind::Scene,
    }
}
