//! The rules of the project panel that do not paint: path helpers, what each
//! kind of entry is and looks like, name validation, and the file operations
//! behind the dialogs.

use std::path::{Path, PathBuf};

use voxel_document::{
    AssetMeta, Guid, duplicate_asset, load_asset_meta, move_asset, save_asset_meta,
};
use voxel_gui::{Rgba, Theme, icons};
use voxel_project::{
    ANIMATION_EXTENSION, AUDIO_RESOURCE_EXTENSION, DocumentKind, Entry, EntryKind,
    PARTICLES_EXTENSION, create_document, create_folder, is_audio_path, remove_entry,
};

use super::open_request::{OpenRequest, request};
use crate::app::actions::EditorAction;
use crate::app::context::EditorContext;
use crate::app::settings::project_state_directory;

/// The dialogs the panel shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModalKind {
    /// A new folder.
    NewFolder,
    /// A new scene.
    NewScene,
    /// A new prefab.
    NewPrefab,
    /// A new interface document.
    NewUi,
    /// A new audio resource.
    NewAudioResource,
    /// A new animation clip.
    NewAnimation,
    /// A new particle effect.
    NewParticles,
    /// A new Rust behaviour.
    NewBehavior,
    /// Rename a file or folder.
    Rename,
    /// Confirm deleting a file or folder.
    Delete,
}

impl ModalKind {
    /// The title of the dialog.
    pub const fn title(self) -> &'static str {
        match self {
            Self::NewFolder => "New Folder",
            Self::NewScene => "New Scene",
            Self::NewPrefab => "New Prefab",
            Self::NewUi => "New Interface",
            Self::NewAudioResource => "New Audio Resource",
            Self::NewAnimation => "New Animation",
            Self::NewParticles => "New Particle Effect",
            Self::NewBehavior => "New Behaviour",
            Self::Rename => "Rename",
            Self::Delete => "Delete",
        }
    }

    /// The name the field starts with.
    pub const fn initial_name(self) -> &'static str {
        match self {
            Self::NewFolder => "New Folder",
            Self::NewScene => "New Scene",
            Self::NewPrefab => "New Prefab",
            Self::NewUi => "New Interface",
            Self::NewAudioResource => "New Audio Resource",
            Self::NewAnimation => "New Animation",
            Self::NewParticles => "New Particles",
            Self::NewBehavior => "New Behaviour",
            Self::Rename | Self::Delete => "",
        }
    }

    /// The kind of document a creation dialog makes.
    pub const fn document(self) -> Option<DocumentKind> {
        match self {
            Self::NewScene => Some(DocumentKind::Scene),
            Self::NewPrefab => Some(DocumentKind::Prefab),
            Self::NewUi => Some(DocumentKind::Ui),
            Self::NewAudioResource => Some(DocumentKind::AudioResource),
            Self::NewAnimation => Some(DocumentKind::Animation),
            Self::NewParticles => Some(DocumentKind::Particles),
            _ => None,
        }
    }

    /// What the thing created is called in "needs a name".
    pub const fn noun(self) -> &'static str {
        match self {
            Self::NewFolder => "folder",
            Self::NewBehavior => "behaviour",
            Self::Rename => "entry",
            _ => "document",
        }
    }
}

/// The folder part of a project-relative path; empty at the project root.
pub fn parent_of(relative: &str) -> String {
    relative
        .rfind('/')
        .map_or_else(String::new, |slash| relative[..slash].to_owned())
}

/// The final component of a project-relative path.
pub fn name_of(relative: &str) -> String {
    relative
        .rfind('/')
        .map_or(relative, |slash| &relative[slash + 1..])
        .to_owned()
}

/// Joins a folder and a name into a project-relative path.
pub fn joined(folder: &str, name: &str) -> String {
    if folder.is_empty() {
        name.to_owned()
    } else {
        format!("{folder}/{name}")
    }
}

/// Resolves a project-relative path against the project root.
pub fn absolute_of(root: &Path, relative: &str) -> PathBuf {
    root.join(relative)
}

/// Whether an entry kind opens as a document.
pub const fn is_document_entry(kind: EntryKind) -> bool {
    matches!(kind, EntryKind::Scene | EntryKind::Prefab | EntryKind::Ui)
}

/// Whether an entry kind can be added to a document.
pub const fn is_placeable_entry(kind: EntryKind) -> bool {
    matches!(
        kind,
        EntryKind::Vox
            | EntryKind::Prefab
            | EntryKind::Ui
            | EntryKind::Audio
            | EntryKind::AudioResource
            | EntryKind::Particles
    )
}

/// Whether an entry kind is edited in an outside program.
pub const fn is_editable_entry(kind: EntryKind) -> bool {
    matches!(kind, EntryKind::Source | EntryKind::Text)
}

/// Whether an entry kind is something to listen to.
pub const fn is_audio_entry(kind: EntryKind) -> bool {
    matches!(kind, EntryKind::Audio | EntryKind::AudioResource)
}

/// The icon of an entry kind.
pub const fn glyph_for(kind: EntryKind) -> char {
    match kind {
        EntryKind::Folder => icons::FOLDER,
        EntryKind::Vox => icons::VOXEL,
        EntryKind::Scene => icons::SCENE,
        EntryKind::Prefab => icons::PREFAB,
        EntryKind::Ui | EntryKind::Text => icons::TEXT,
        EntryKind::Audio => icons::AUDIO,
        EntryKind::AudioResource => icons::AUDIO_LIST,
        EntryKind::Animation => icons::ANIMATION,
        EntryKind::Particles => icons::PARTICLES,
        EntryKind::Source => icons::SCRIPT,
        EntryKind::Other => icons::FILE,
    }
}

/// The colour of an entry kind's icon.
pub fn color_for(kind: EntryKind, theme: &Theme) -> Rgba {
    let palette = theme.palette;
    match kind {
        EntryKind::Scene | EntryKind::Prefab | EntryKind::Ui => palette.accent,
        EntryKind::Source => palette.warning,
        EntryKind::Vox => palette.text,
        EntryKind::Audio | EntryKind::AudioResource => palette.axis_z,
        EntryKind::Animation => palette.axis_y,
        EntryKind::Particles => palette.axis_x,
        EntryKind::Folder | EntryKind::Text | EntryKind::Other => palette.text_secondary,
    }
}

/// The extension a document created by a dialog carries.
pub const fn document_extension(kind: DocumentKind) -> &'static str {
    match kind {
        DocumentKind::Scene => ".scene",
        DocumentKind::Prefab => ".prefab",
        DocumentKind::Ui => ".ui",
        DocumentKind::AudioResource => AUDIO_RESOURCE_EXTENSION,
        DocumentKind::Animation => ANIMATION_EXTENSION,
        DocumentKind::Particles => PARTICLES_EXTENSION,
    }
}

/// The name a document is created under: the typed name with the extension of
/// its kind added when missing.
pub fn document_name(wanted: &str, kind: DocumentKind) -> String {
    let extension = document_extension(kind);
    if wanted.ends_with(extension) {
        wanted.to_owned()
    } else {
        format!("{wanted}{extension}")
    }
}

/// Why a typed name cannot be used in a dialog, or none when it can. `folder`
/// is the project-relative folder the entry goes in and `target` the entry
/// being renamed.
pub fn validate_name(
    kind: ModalKind,
    typed: &str,
    root: &Path,
    folder: &str,
    target: &str,
) -> Option<String> {
    if kind == ModalKind::Delete {
        return None;
    }
    if typed.is_empty() {
        return Some(format!("The {} needs a name", kind.noun()));
    }
    if typed.contains(['/', '\\']) || typed == "." || typed == ".." {
        return Some("A name cannot contain slashes".to_owned());
    }
    if kind == ModalKind::NewBehavior {
        return None;
    }
    let full = match (kind, kind.document()) {
        (ModalKind::Rename, _) => typed.to_owned(),
        (_, Some(document)) => document_name(typed, document),
        _ => typed.to_owned(),
    };
    let parent = if kind == ModalKind::Rename {
        parent_of(target)
    } else {
        folder.to_owned()
    };
    if kind == ModalKind::Rename && typed == name_of(target) {
        return None;
    }
    absolute_of(root, &joined(&parent, &full))
        .exists()
        .then(|| format!("{full} already exists"))
}

/// The entries matching a search, best match first.
pub fn search_matches<'a>(files: &'a [Entry], query: &str) -> Vec<&'a Entry> {
    let mut scored: Vec<(&Entry, f32)> = files
        .iter()
        .filter_map(|entry| {
            super::search::subsequence_score(query, &entry.relative).map(|score| (entry, score))
        })
        .collect();
    scored.sort_by(|a, b| b.1.total_cmp(&a.1));
    scored.into_iter().map(|(entry, _)| entry).collect()
}

/// The folders directly inside a folder, in listing order.
pub fn child_folders<'a>(folders: &'a [Entry], parent: &str) -> Vec<&'a Entry> {
    folders
        .iter()
        .filter(|folder| parent_of(&folder.relative) == parent)
        .collect()
}

/// The files directly inside a folder, in listing order.
pub fn files_in<'a>(files: &'a [Entry], folder: &str) -> Vec<&'a Entry> {
    files
        .iter()
        .filter(|entry| parent_of(&entry.relative) == folder)
        .collect()
}

/// Rescans the project listing and the asset library.
pub fn rescan(context: &mut EditorContext) {
    context.project_tree.scan();
    context.assets.rescan();
}

/// Adds an asset to the open document under the primary selection, logging the
/// result.
pub fn place(context: &mut EditorContext, relative: &str) {
    let context = &mut *context;
    let Some(document) = context.documents.current_mut() else {
        return;
    };
    let parent = document.selection().primary();
    match voxel_authoring::document::instantiate_asset(
        document,
        context.registry.schema_set(),
        context.assets.index(),
        relative,
        parent,
    ) {
        Ok(_) => context.console.info(format!("Added {relative}")),
        Err(problem) => context.console.error(problem),
    }
}

/// Opens an entry by kind: documents and editors in their panels, models are
/// placed, audio is previewed, anything else goes to the system handler.
pub fn open_entry(context: &mut EditorContext, entry: &Entry) {
    let relative = entry.relative.clone();
    match entry.kind {
        kind if is_document_entry(kind) => context
            .actions
            .request(EditorAction::OpenDocument, relative),
        EntryKind::Vox => place(context, &relative),
        EntryKind::Animation => request(OpenRequest::Animation(relative)),
        EntryKind::Particles => request(OpenRequest::Particles(relative)),
        kind if is_audio_entry(kind) => {
            request(OpenRequest::PreviewAudio(relative.clone()));
            if kind == EntryKind::AudioResource {
                request(OpenRequest::AudioResource(relative));
            }
        }
        _ => {
            let absolute = absolute_of(context.project_tree.root(), &relative);
            if !voxel_window::open_path(&absolute) {
                context.console.error(format!("Could not open {relative}"));
            }
        }
    }
}

/// Moves an asset into a folder, journaling the move, then rescans.
pub fn move_entry(context: &mut EditorContext, relative: &str, folder: &str) {
    if parent_of(relative) == folder || relative == folder {
        return;
    }
    let target = joined(folder, &name_of(relative));
    let root = context.project_tree.root().to_path_buf();
    let journal = project_state_directory(&context.project_root);
    match move_asset(
        &absolute_of(&root, relative),
        &absolute_of(&root, &target),
        Some(&journal),
    ) {
        Ok(()) => {
            rescan(context);
            context
                .console
                .info(format!("Moved {relative} to {target}"));
        }
        Err(problem) => context.console.error(problem),
    }
}

/// The first free numbered name beside a file: `stem 1.ext`, `stem 2.ext`...
pub fn duplicate_target(source: &Path) -> PathBuf {
    let stem = source
        .file_stem()
        .map_or_else(String::new, |stem| stem.to_string_lossy().into_owned());
    let extension = source
        .extension()
        .map_or_else(String::new, |ext| format!(".{}", ext.to_string_lossy()));
    let directory = source.parent().map(Path::to_path_buf).unwrap_or_default();
    let mut target = directory.join(format!("{stem} 1{extension}"));
    for attempt in 1..1000 {
        target = directory.join(format!("{stem} {attempt}{extension}"));
        if !target.exists() {
            break;
        }
    }
    target
}

/// Copies an asset beside the original under a new identity, then rescans.
pub fn duplicate_entry(context: &mut EditorContext, entry: &Entry) {
    let source = absolute_of(context.project_tree.root(), &entry.relative);
    let target = duplicate_target(&source);
    match duplicate_asset(&source, &target, is_audio_path(&source)) {
        Ok(_) => {
            rescan(context);
            context
                .console
                .success(format!("Duplicated {}", entry.relative));
        }
        Err(problem) => context.console.error(problem),
    }
}

/// Creates a folder inside `folder`.
pub fn commit_create_folder(
    context: &mut EditorContext,
    folder: &str,
    wanted: &str,
) -> Result<(), String> {
    if wanted.is_empty() {
        return Err("The folder needs a name".to_owned());
    }
    let relative = joined(folder, wanted);
    let made = create_folder(&absolute_of(context.project_tree.root(), &relative));
    if !made.ok {
        return Err(made.message);
    }
    context.project_tree.scan();
    context.console.info(format!("Created {relative}"));
    Ok(())
}

/// Creates a document inside `folder` and asks for it to be opened.
pub fn commit_create_document(
    context: &mut EditorContext,
    folder: &str,
    wanted: &str,
    kind: DocumentKind,
) -> Result<(), String> {
    if wanted.is_empty() {
        return Err("The document needs a name".to_owned());
    }
    let relative = joined(folder, &document_name(wanted, kind));
    let made = create_document(&absolute_of(context.project_tree.root(), &relative), kind);
    if !made.ok {
        return Err(made.message);
    }
    rescan(context);
    context.console.success(format!("Created {relative}"));
    match kind {
        DocumentKind::AudioResource => request(OpenRequest::AudioResource(relative)),
        DocumentKind::Animation => request(OpenRequest::Animation(relative)),
        DocumentKind::Particles => request(OpenRequest::Particles(relative)),
        _ => context
            .actions
            .request(EditorAction::OpenDocument, relative),
    }
    Ok(())
}

/// Asks for a Rust behaviour to be created.
pub fn commit_create_behavior(context: &mut EditorContext, wanted: &str) -> Result<(), String> {
    if wanted.is_empty() {
        return Err("The behaviour needs a name".to_owned());
    }
    context
        .actions
        .request(EditorAction::NewBehavior, wanted.to_owned());
    Ok(())
}

/// Renames a file or folder, journaling the move; an empty or unchanged name
/// does nothing.
pub fn commit_rename(
    context: &mut EditorContext,
    target: &str,
    wanted: &str,
) -> Result<(), String> {
    if wanted.is_empty() || wanted == name_of(target) {
        return Ok(());
    }
    let root = context.project_tree.root().to_path_buf();
    let journal = project_state_directory(&context.project_root);
    let to = joined(&parent_of(target), wanted);
    move_asset(
        &absolute_of(&root, target),
        &absolute_of(&root, &to),
        Some(&journal),
    )?;
    rescan(context);
    context
        .console
        .info(format!("Renamed {target} to {wanted}"));
    Ok(())
}

/// Deletes a file or folder; returns the folder to show afterwards when the
/// current one went with it.
pub fn commit_delete(
    context: &mut EditorContext,
    target: &str,
    current_folder: &str,
) -> Result<String, String> {
    let gone = remove_entry(&absolute_of(context.project_tree.root(), target));
    if !gone.ok {
        return Err(gone.message);
    }
    rescan(context);
    context.console.info(format!("Deleted {target}"));
    let inside = current_folder == target
        || current_folder
            .strip_prefix(target)
            .is_some_and(|rest| rest.starts_with('/'));
    Ok(if inside {
        parent_of(target)
    } else {
        current_folder.to_owned()
    })
}

/// The path that holds the later copy in a "used by A and B" clash line.
pub fn clash_victim(line: &str) -> Option<&str> {
    line.rsplit_once(" and ").map(|(_, later)| later)
}

/// Gives every asset that shares an identity with another a new identity, the
/// later copy of each clash; returns how many were repaired.
pub fn repair_conflicts(context: &mut EditorContext) -> usize {
    let victims: Vec<String> = context
        .assets
        .index()
        .duplicates()
        .iter()
        .filter_map(|line| clash_victim(line).map(str::to_owned))
        .collect();
    let root = context.project_tree.root().to_path_buf();
    let mut repaired = 0;
    for relative in victims {
        let path = absolute_of(&root, &relative);
        let policy = load_asset_meta(&path)
            .ok()
            .flatten()
            .map(|meta| meta.audio_policy)
            .unwrap_or_default();
        let meta = AssetMeta {
            id: Guid::generate(),
            audio_policy: policy,
        };
        match save_asset_meta(&path, &meta, is_audio_path(&path)) {
            Ok(()) => repaired += 1,
            Err(problem) => context.console.error(problem),
        }
    }
    if repaired > 0 {
        rescan(context);
        context
            .console
            .success(format!("Gave {repaired} asset(s) a new identity"));
    }
    repaired
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::ScratchDirectory;

    /// Paths split and join at slashes.
    #[test]
    fn path_helpers() {
        assert_eq!(parent_of("a/b/c.vox"), "a/b");
        assert_eq!(parent_of("c.vox"), "");
        assert_eq!(name_of("a/b/c.vox"), "c.vox");
        assert_eq!(joined("", "x"), "x");
        assert_eq!(joined("a", "x"), "a/x");
    }

    /// Documents get the extension of their kind once.
    #[test]
    fn document_names_get_extensions() {
        assert_eq!(document_name("level", DocumentKind::Scene), "level.scene");
        assert_eq!(
            document_name("level.scene", DocumentKind::Scene),
            "level.scene"
        );
        assert_eq!(document_name("fx", DocumentKind::Particles), "fx.particles");
    }

    /// Names are refused when empty, with slashes, or already taken.
    #[test]
    fn names_are_validated() {
        let scratch = ScratchDirectory::new("names");
        let root = scratch.path();
        assert!(std::fs::write(root.join("old.scene"), "x").is_ok());
        let check = |kind, typed: &str, target: &str| validate_name(kind, typed, root, "", target);
        assert!(check(ModalKind::NewScene, "", "").is_some());
        assert!(check(ModalKind::NewScene, "a/b", "").is_some());
        assert!(check(ModalKind::NewScene, "old", "").is_some());
        assert!(check(ModalKind::NewScene, "fresh", "").is_none());
        assert!(check(ModalKind::Rename, "old.scene", "old.scene").is_none());
        assert!(check(ModalKind::Delete, "", "old.scene").is_none());
    }

    /// The first free numbered copy name is chosen.
    #[test]
    fn duplicates_are_numbered() {
        let scratch = ScratchDirectory::new("duplicates");
        let source = scratch.path().join("tree.vox");
        assert!(std::fs::write(&source, "x").is_ok());
        assert_eq!(duplicate_target(&source), scratch.path().join("tree 1.vox"));
        assert!(std::fs::write(scratch.path().join("tree 1.vox"), "x").is_ok());
        assert_eq!(duplicate_target(&source), scratch.path().join("tree 2.vox"));
    }

    /// Kinds that open, place and edit are told apart.
    #[test]
    fn entry_kinds_are_classified() {
        assert!(is_document_entry(EntryKind::Scene));
        assert!(!is_document_entry(EntryKind::Vox));
        assert!(is_placeable_entry(EntryKind::Vox));
        assert!(!is_placeable_entry(EntryKind::Scene));
        assert!(is_editable_entry(EntryKind::Source));
        assert!(is_audio_entry(EntryKind::Audio));
    }

    /// The later path of a clash line is the one to repair.
    #[test]
    fn clash_lines_name_the_later_copy() {
        assert_eq!(
            clash_victim("abc is used by a.vox and b/c.vox"),
            Some("b/c.vox")
        );
        assert_eq!(clash_victim("nothing"), None);
    }

    /// Searching ranks tighter matches first.
    #[test]
    fn search_orders_by_score() {
        let entry = |relative: &str| Entry {
            relative: relative.to_owned(),
            kind: EntryKind::Vox,
        };
        let files = [entry("props/loud_amplifier.vox"), entry("lamppost.vox")];
        let found = search_matches(&files, "lamp");
        assert_eq!(found[0].relative, "lamppost.vox");
        assert_eq!(found.len(), 2);
    }

    /// Creating, renaming and deleting go through the real files.
    #[test]
    fn file_operations_round_trip() {
        let scratch = ScratchDirectory::new("operations");
        let mut context = EditorContext::new();
        context.project_tree.set_root(scratch.path().to_path_buf());
        context.project_root = scratch.path().to_path_buf();
        assert!(commit_create_folder(&mut context, "", "props").is_ok());
        assert!(commit_create_folder(&mut context, "", "props").is_err());
        assert!(commit_create_document(&mut context, "props", "lvl", DocumentKind::Prefab).is_ok());
        assert!(scratch.path().join("props/lvl.prefab").exists());
        assert!(commit_rename(&mut context, "props/lvl.prefab", "other.prefab").is_ok());
        assert!(scratch.path().join("props/other.prefab").exists());
        let folder = commit_delete(&mut context, "props", "props");
        assert_eq!(folder, Ok(String::new()));
        assert!(!scratch.path().join("props").exists());
    }
}
