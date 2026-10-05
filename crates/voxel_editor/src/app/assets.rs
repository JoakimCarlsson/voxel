//! The asset library the editor opens projects with: the typed library of
//! `voxel_assets`, which the stage realizes documents from.

use std::path::Path;

use voxel_project::AssetIndex;

use super::context::AssetLibrary;

impl AssetLibrary for voxel_assets::AssetLibrary {
    /// The asset root.
    fn root(&self) -> &Path {
        voxel_assets::AssetLibrary::root(self)
    }

    /// The identities of the assets.
    fn index(&self) -> &AssetIndex {
        voxel_assets::AssetLibrary::index(self)
    }

    /// The identities of the assets, mutable.
    fn index_mut(&mut self) -> &mut AssetIndex {
        voxel_assets::AssetLibrary::index_mut(self)
    }

    /// Drops every loaded asset.
    fn clear(&mut self) {
        voxel_assets::AssetLibrary::clear(self);
    }

    /// Drops the asset at a path.
    fn forget(&mut self, relative: &str) {
        voxel_assets::AssetLibrary::forget(self, relative);
    }

    /// Scans the root again.
    fn rescan(&mut self) {
        voxel_assets::AssetLibrary::rescan(self);
    }

    /// This library.
    fn library_mut(&mut self) -> Option<&mut voxel_assets::AssetLibrary> {
        Some(self)
    }
}

/// Opens the typed library over an asset root, boxed as the editor holds it.
pub fn typed_library(root: &Path) -> Box<dyn AssetLibrary> {
    Box::new(voxel_assets::AssetLibrary::new(root.to_path_buf()))
}
