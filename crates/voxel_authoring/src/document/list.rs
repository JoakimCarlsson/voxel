//! The open documents of the editor and which of them is current.

use std::path::Path;

use voxel_document::{EntityAsset, SceneAsset};

use crate::document::document::Document;
use crate::document::kind::DocumentKind;

/// The open documents of the editor and which of them is current.
#[derive(Clone, Debug, Default)]
pub struct DocumentList {
    /// The open documents in tab order.
    documents: Vec<Document>,
    /// The index of the current document.
    current: usize,
}

impl DocumentList {
    /// Appends a document and makes it current; returns its index.
    pub fn add(&mut self, document: Document) -> usize {
        self.documents.push(document);
        self.current = self.documents.len() - 1;
        self.current
    }

    /// Adds a new empty document of a kind and makes it current. Returns its
    /// index.
    pub fn create(&mut self, kind: DocumentKind) -> usize {
        self.add(match kind {
            DocumentKind::Scene => Document::scene(Default::default(), SceneAsset::default()),
            DocumentKind::Prefab => Document::prefab(Default::default(), EntityAsset::default()),
            DocumentKind::Ui => Document::ui(Default::default(), EntityAsset::default()),
        })
    }

    /// Removes the document at the index and keeps the current index in range;
    /// an out of range index is ignored.
    pub fn close(&mut self, index: usize) {
        if index >= self.documents.len() {
            return;
        }
        self.documents.remove(index);
        if self.documents.is_empty() {
            self.current = 0;
            return;
        }
        self.current = self.current.min(self.documents.len() - 1);
    }

    /// Makes the document at the index current; an out of range index is
    /// ignored.
    pub fn set_current(&mut self, index: usize) {
        if index < self.documents.len() {
            self.current = index;
        }
    }

    /// Whether no document is open.
    pub fn is_empty(&self) -> bool {
        self.documents.is_empty()
    }

    /// The number of open documents.
    pub fn len(&self) -> usize {
        self.documents.len()
    }

    /// The index of the current document.
    pub fn current_index(&self) -> usize {
        self.current
    }

    /// The current document, or `None` when none is open.
    pub fn current(&self) -> Option<&Document> {
        self.documents.get(self.current)
    }

    /// The current document, mutable, or `None` when none is open.
    pub fn current_mut(&mut self) -> Option<&mut Document> {
        self.documents.get_mut(self.current)
    }

    /// The document at the index.
    pub fn at(&self, index: usize) -> Option<&Document> {
        self.documents.get(index)
    }

    /// The document at the index, mutable.
    pub fn at_mut(&mut self, index: usize) -> Option<&mut Document> {
        self.documents.get_mut(index)
    }

    /// The index of the document saved at a path.
    pub fn find(&self, path: &Path) -> Option<usize> {
        self.documents
            .iter()
            .position(|document| document.path() == path)
    }

    /// Whether any open document has unsaved changes.
    pub fn any_modified(&self) -> bool {
        self.documents.iter().any(Document::modified)
    }

    /// The open documents in tab order.
    pub fn documents(&self) -> &[Document] {
        &self.documents
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each kind creates a document of that kind with its own untitled name.
    #[test]
    fn creating_makes_a_document_of_the_kind() {
        let mut list = DocumentList::default();
        for (kind, title) in [
            (DocumentKind::Scene, "Untitled Scene"),
            (DocumentKind::Prefab, "Untitled Prefab"),
            (DocumentKind::Ui, "Untitled Interface"),
        ] {
            let index = list.create(kind);
            assert_eq!(list.at(index).map(Document::kind), Some(kind));
            assert_eq!(list.at(index).map(Document::title).as_deref(), Some(title));
        }
    }
}
