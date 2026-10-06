//! The data logic of the `.audio` resource editor: loading, editing the
//! entries and settings, saving and the pending open request.

use std::path::Path;
use std::sync::{Mutex, PoisonError};

use voxel_audio::SelectionMode;
use voxel_document::{
    AssetMeta, AssetReference, AudioPolicy, AudioResource, Guid, ensure_asset_meta,
    load_asset_meta, read_audio_text, read_text_file, replace_file, save_asset_meta,
    validate_audio, write_audio_text,
};

use super::host::{AudioAssets, Console};

/// The labels of the selection modes, in the order of [`SelectionMode`].
pub const MODE_LABELS: [&str; 3] = ["Sequential", "Shuffle", "Random"];

/// The largest "avoid recent" count the editor offers.
pub const AVOID_RECENT_MAXIMUM: i32 = 64;

/// Returns the storage for the pending resource request.
fn requested() -> &'static Mutex<String> {
    static WANTED: Mutex<String> = Mutex::new(String::new());
    &WANTED
}

/// Requests that the panel open a resource on its next draw.
pub fn open_audio_resource(relative: &str) {
    relative.clone_into(&mut requested().lock().unwrap_or_else(PoisonError::into_inner));
}

/// Returns the pending resource request, empty once the panel has taken it.
pub fn requested_audio_resource() -> String {
    requested()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

/// Takes the pending resource request, leaving it empty.
pub fn take_requested_audio_resource() -> String {
    std::mem::take(&mut *requested().lock().unwrap_or_else(PoisonError::into_inner))
}

/// Returns the index of a selection mode in [`MODE_LABELS`].
pub fn mode_index(mode: SelectionMode) -> usize {
    match mode {
        SelectionMode::Sequential => 0,
        SelectionMode::Shuffle => 1,
        SelectionMode::Random => 2,
    }
}

/// Returns the selection mode at an index of [`MODE_LABELS`]; random beyond it.
pub fn mode_at(index: usize) -> SelectionMode {
    match index {
        0 => SelectionMode::Sequential,
        1 => SelectionMode::Shuffle,
        _ => SelectionMode::Random,
    }
}

/// Loads an `.audio` file, taking its identity from the sidecar.
///
/// # Errors
///
/// Returns the reason the file could not be read or parsed.
pub fn load_audio_resource(path: &Path) -> Result<AudioResource, String> {
    let text = read_text_file(path)?;
    let mut asset = read_audio_text(&text)?;
    asset.id = load_asset_meta(path)?.map_or(Guid::NONE, |meta| meta.id);
    Ok(asset)
}

/// Saves an `.audio` file, keeping the previous contents in the backup
/// directory when given, and writes its sidecar: the asset's identity when it
/// has one, else a new one. Returns the identity.
///
/// # Errors
///
/// Returns the reason the file or its sidecar could not be written.
pub fn save_audio_resource(
    asset: &AudioResource,
    path: &Path,
    backup_directory: Option<&Path>,
) -> Result<Guid, String> {
    replace_file(path, write_audio_text(asset).as_bytes(), backup_directory)?;
    if asset.id.valid() {
        save_asset_meta(
            path,
            &AssetMeta {
                id: asset.id,
                audio_policy: AudioPolicy::Automatic,
            },
            false,
        )?;
        Ok(asset.id)
    } else {
        Ok(ensure_asset_meta(path, false)?.id)
    }
}

/// The state of the audio resource panel: the open resource, its edits and the
/// last error.
#[derive(Debug, Default)]
pub struct AudioResourceEditor {
    /// Whether the panel is shown.
    visible: bool,
    /// Whether the resource has unsaved edits.
    dirty: bool,
    /// The project-relative path of the open resource, empty when none.
    relative: String,
    /// The last load or save error, empty when none.
    error: String,
    /// The resource being edited.
    asset: AudioResource,
}

impl AudioResourceEditor {
    /// Returns the panel identifier, `audio_resource`.
    pub fn id(&self) -> &'static str {
        "audio_resource"
    }

    /// Returns the panel title.
    pub fn title(&self) -> &'static str {
        "Audio Resource"
    }

    /// Tells whether the panel is shown.
    pub fn visible(&self) -> bool {
        self.visible
    }

    /// Shows or hides the panel.
    pub fn set_visible(&mut self, visible: bool) {
        self.visible = visible;
    }

    /// Tells whether the resource has unsaved edits.
    pub fn dirty(&self) -> bool {
        self.dirty
    }

    /// Returns the project-relative path of the open resource, or empty.
    pub fn relative(&self) -> &str {
        &self.relative
    }

    /// Returns the last load or save error, or empty.
    pub fn error(&self) -> &str {
        &self.error
    }

    /// Returns the resource being edited.
    pub fn asset(&self) -> &AudioResource {
        &self.asset
    }

    /// Returns what the panel shows in place of a resource: the error, or the
    /// hint to open one.
    pub fn placeholder(&self) -> &str {
        if self.error.is_empty() {
            "Double-click a .audio resource in the Project panel."
        } else {
            &self.error
        }
    }

    /// Opens the pending request, if any, and shows the panel. Returns whether
    /// a request was taken.
    pub fn take_request(&mut self, assets: &dyn AudioAssets) -> bool {
        let wanted = take_requested_audio_resource();
        if wanted.is_empty() {
            return false;
        }
        self.load(assets, &wanted);
        self.visible = true;
        true
    }

    /// Loads a resource from the project, recording the error on failure.
    pub fn load(&mut self, assets: &dyn AudioAssets, relative: &str) {
        self.error.clear();
        self.dirty = false;
        relative.clone_into(&mut self.relative);
        self.asset = AudioResource::default();
        match load_audio_resource(&assets.root().join(relative)) {
            Ok(asset) => self.asset = asset,
            Err(problem) => {
                self.error = problem;
                self.relative.clear();
            }
        }
    }

    /// Reloads the open resource, discarding edits.
    pub fn revert(&mut self, assets: &dyn AudioAssets) {
        let relative = self.relative.clone();
        self.load(assets, &relative);
    }

    /// Saves the edited resource, rescans assets and logs the outcome.
    pub fn save(&mut self, assets: &mut dyn AudioAssets, console: &mut dyn Console) {
        if self.relative.is_empty() {
            return;
        }
        let backup = assets.backup_directory();
        let path = assets.root().join(&self.relative);
        match save_audio_resource(&self.asset, &path, backup.as_deref()) {
            Ok(_) => {
                assets.saved(&self.relative);
                self.dirty = false;
                console.success(&format!("Saved {}", self.relative));
            }
            Err(problem) => {
                console.error(&problem);
                self.error = problem;
            }
        }
    }

    /// Sets the selection mode.
    pub fn set_mode(&mut self, mode: SelectionMode) {
        self.asset.mode = mode;
        self.dirty = true;
    }

    /// Sets how many recent entries are avoided; negative counts become zero.
    pub fn set_avoid_recent(&mut self, count: i32) {
        self.asset.avoid_recent = u32::try_from(count.max(0)).unwrap_or(0);
        self.dirty = true;
    }

    /// Sets the minimum gain, raising the maximum to match.
    pub fn set_gain_minimum(&mut self, value: f32) {
        self.asset.gain.minimum = value;
        self.asset.gain.maximum = self.asset.gain.maximum.max(value);
        self.dirty = true;
    }

    /// Sets the maximum gain, lowering the minimum to match.
    pub fn set_gain_maximum(&mut self, value: f32) {
        self.asset.gain.maximum = value;
        self.asset.gain.minimum = self.asset.gain.minimum.min(value);
        self.dirty = true;
    }

    /// Sets the minimum pitch, raising the maximum to match.
    pub fn set_pitch_minimum(&mut self, value: f32) {
        self.asset.pitch.minimum = value;
        self.asset.pitch.maximum = self.asset.pitch.maximum.max(value);
        self.dirty = true;
    }

    /// Sets the maximum pitch, lowering the minimum to match.
    pub fn set_pitch_maximum(&mut self, value: f32) {
        self.asset.pitch.maximum = value;
        self.asset.pitch.minimum = self.asset.pitch.minimum.min(value);
        self.dirty = true;
    }

    /// Sets the weight of an entry; out-of-range indices are ignored.
    pub fn set_entry_weight(&mut self, index: usize, weight: f32) {
        if let Some(entry) = self.asset.entries.get_mut(index) {
            entry.weight = weight;
            self.dirty = true;
        }
    }

    /// Sets the gain of an entry; out-of-range indices are ignored.
    pub fn set_entry_gain(&mut self, index: usize, gain: f32) {
        if let Some(entry) = self.asset.entries.get_mut(index) {
            entry.gain = gain;
            self.dirty = true;
        }
    }

    /// Points an entry at the asset dropped on it, if the project knows the
    /// path. Returns whether the entry changed.
    pub fn drop_clip(&mut self, assets: &dyn AudioAssets, index: usize, dropped: &str) -> bool {
        let Some(asset) = assets.asset_id(dropped) else {
            return false;
        };
        let Some(entry) = self.asset.entries.get_mut(index) else {
            return false;
        };
        entry.clip = AssetReference {
            asset,
            last_known_path: dropped.to_owned(),
        };
        self.dirty = true;
        true
    }

    /// Moves an entry up one place; the first entry cannot move.
    pub fn move_up(&mut self, index: usize) {
        if index == 0 || index >= self.asset.entries.len() {
            return;
        }
        self.asset.entries.swap(index, index - 1);
        self.dirty = true;
    }

    /// Removes an entry; out-of-range indices are ignored.
    pub fn remove(&mut self, index: usize) {
        if index < self.asset.entries.len() {
            self.asset.entries.remove(index);
            self.dirty = true;
        }
    }

    /// Appends an empty entry with a new identity.
    pub fn add_entry(&mut self) {
        self.asset.entries.push(voxel_document::AudioEntry {
            id: Guid::generate(),
            ..voxel_document::AudioEntry::default()
        });
        self.dirty = true;
    }

    /// Returns the problems of the edited resource, one sentence each.
    pub fn problems(&self) -> Vec<String> {
        validate_audio(&self.asset)
    }

    /// Returns the project path of an entry's clip, or empty when it has none
    /// or the project no longer holds it.
    pub fn entry_path(&self, assets: &dyn AudioAssets, index: usize) -> String {
        self.asset
            .entries
            .get(index)
            .filter(|entry| entry.clip.asset.valid())
            .and_then(|entry| assets.asset_path(entry.clip.asset))
            .unwrap_or_default()
    }

    /// Returns the label of an entry: its clip's path, "(no clip)" or the last
    /// known path marked missing.
    pub fn entry_label(&self, assets: &dyn AudioAssets, index: usize) -> String {
        let path = self.entry_path(assets, index);
        if !path.is_empty() {
            return path;
        }
        match self.asset.entries.get(index) {
            Some(entry) if !entry.clip.last_known_path.is_empty() => {
                format!("{} (missing)", entry.clip.last_known_path)
            }
            _ => "(no clip)".to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use super::super::preview::fixtures::{FakeAssets, Recorder};
    use super::*;

    /// Makes a fresh directory under the user's cache, not `/tmp`.
    fn scratch(name: &str) -> PathBuf {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_default();
        let directory = home
            .join(".cache/scratch/voxel/audio_editor")
            .join(name)
            .join(format!("{:x}", Guid::generate().low));
        let _ = fs::create_dir_all(&directory);
        directory
    }

    /// The request is stored, read back and taken.
    #[test]
    fn open_request_round_trip() {
        open_audio_resource("audio/steps.audio");
        assert_eq!(requested_audio_resource(), "audio/steps.audio");
        assert_eq!(take_requested_audio_resource(), "audio/steps.audio");
        open_audio_resource("");
        assert_eq!(requested_audio_resource(), "");
    }

    /// Saving writes the file and sidecar, and loading restores the edits.
    #[test]
    fn save_load_round_trip() {
        let root = scratch("round_trip");
        let mut assets = FakeAssets::new(&root);
        let mut console = Recorder::default();
        let mut editor = AudioResourceEditor::default();
        let path = root.join("audio/steps.audio");
        let mut resource = AudioResource::default();
        resource.entries.push(voxel_document::AudioEntry {
            id: Guid::generate(),
            ..voxel_document::AudioEntry::default()
        });
        let identity = save_audio_resource(&resource, &path, None);
        assert!(identity.as_ref().is_ok_and(|id| id.valid()));

        editor.load(&assets, "audio/steps.audio");
        assert_eq!(editor.error(), "");
        assert_eq!(editor.asset().entries.len(), 1);
        assert_eq!(Ok(editor.asset().id), identity);
        editor.set_mode(SelectionMode::Shuffle);
        assert!(editor.dirty());
        editor.save(&mut assets, &mut console);
        assert!(!editor.dirty());
        assert_eq!(console.successes, vec!["Saved audio/steps.audio"]);
        assert_eq!(assets.saved, vec!["audio/steps.audio"]);

        editor.set_mode(SelectionMode::Sequential);
        editor.revert(&assets);
        assert_eq!(editor.asset().mode, SelectionMode::Shuffle);
        assert!(!editor.dirty());
        let _ = fs::remove_dir_all(&root);
    }

    /// A missing file records the error and closes the resource.
    #[test]
    fn load_failure_records_error() {
        let root = scratch("missing");
        let assets = FakeAssets::new(&root);
        let mut editor = AudioResourceEditor::default();
        editor.load(&assets, "audio/none.audio");
        assert!(!editor.error().is_empty());
        assert_eq!(editor.relative(), "");
        assert_eq!(editor.placeholder(), editor.error());
        let _ = fs::remove_dir_all(&root);
    }

    /// The pending request opens the resource and shows the panel.
    #[test]
    fn request_opens_and_shows() {
        let root = scratch("request");
        let assets = FakeAssets::new(&root);
        let mut editor = AudioResourceEditor::default();
        assert!(!editor.visible());
        assert_eq!(editor.id(), "audio_resource");
        assert_eq!(editor.title(), "Audio Resource");
        assert!(!editor.take_request(&assets));
        open_audio_resource("audio/none.audio");
        assert!(editor.take_request(&assets));
        assert!(editor.visible());
        assert_eq!(requested_audio_resource(), "");
        let _ = fs::remove_dir_all(&root);
    }

    /// Range setters keep the minimum below the maximum.
    #[test]
    fn ranges_stay_ordered() {
        let mut editor = AudioResourceEditor::default();
        editor.set_gain_minimum(2.0);
        assert_eq!(editor.asset().gain.maximum, 2.0);
        editor.set_gain_maximum(0.5);
        assert_eq!(editor.asset().gain.minimum, 0.5);
        editor.set_pitch_minimum(3.0);
        assert_eq!(editor.asset().pitch.maximum, 3.0);
        editor.set_pitch_maximum(1.5);
        assert_eq!(editor.asset().pitch.minimum, 1.5);
        editor.set_avoid_recent(-4);
        assert_eq!(editor.asset().avoid_recent, 0);
        editor.set_avoid_recent(3);
        assert_eq!(editor.asset().avoid_recent, 3);
    }

    /// Entries are added, moved, removed, weighted and dropped onto.
    #[test]
    fn entry_editing() {
        let root = scratch("entries");
        let mut assets = FakeAssets::new(&root);
        let clip = assets.add("audio/step.wav");
        let mut editor = AudioResourceEditor::default();
        editor.add_entry();
        editor.add_entry();
        editor.add_entry();
        assert_eq!(editor.asset().entries.len(), 3);
        let ids: Vec<Guid> = editor
            .asset()
            .entries
            .iter()
            .map(|entry| entry.id)
            .collect();
        assert!(ids.iter().all(|id| id.valid()));

        editor.move_up(0);
        editor.move_up(2);
        assert_eq!(editor.asset().entries[1].id, ids[2]);
        assert_eq!(editor.asset().entries[2].id, ids[1]);
        editor.set_entry_weight(0, 3.0);
        editor.set_entry_gain(0, 0.5);
        assert_eq!(editor.asset().entries[0].weight, 3.0);
        assert_eq!(editor.asset().entries[0].gain, 0.5);
        editor.set_entry_weight(9, 1.0);

        assert!(!editor.drop_clip(&assets, 0, "audio/unknown.wav"));
        assert!(editor.drop_clip(&assets, 0, "audio/step.wav"));
        assert_eq!(editor.asset().entries[0].clip.asset, clip);
        assert_eq!(editor.entry_label(&assets, 0), "audio/step.wav");
        assert_eq!(editor.entry_label(&assets, 1), "(no clip)");
        editor.asset.entries[1].clip.last_known_path = "old.wav".to_owned();
        assert_eq!(editor.entry_label(&assets, 1), "old.wav (missing)");

        editor.remove(1);
        editor.remove(9);
        assert_eq!(editor.asset().entries.len(), 2);
        let _ = fs::remove_dir_all(&root);
    }

    /// Validation problems come from the resource.
    #[test]
    fn problems_are_listed() {
        let mut editor = AudioResourceEditor::default();
        assert!(!editor.problems().is_empty());
        editor.add_entry();
        assert!(
            editor
                .problems()
                .iter()
                .any(|problem| problem.contains("references no clip"))
        );
    }

    /// Mode labels map to modes and back.
    #[test]
    fn mode_labels() {
        for index in 0..MODE_LABELS.len() {
            assert_eq!(mode_index(mode_at(index)), index);
        }
    }
}
