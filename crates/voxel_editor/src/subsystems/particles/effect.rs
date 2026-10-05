//! The state behind the Particle Effect panel: the open `.particles` file, its
//! dirty flag and error, loading, saving, reverting and publishing every edit
//! to the live previews.

use std::path::{Path, PathBuf};

use voxel_document::{
    AssetMeta, AudioPolicy, Field, Guid, ParticleEffect, ensure_asset_meta, load_asset_meta,
    read_particle_text, read_text_file, replace_file, save_asset_meta, validate_particle,
    write_particle_text,
};

/// The identifier of the panel.
pub const PANEL_ID: &str = "particle_effect";
/// The title of the panel.
pub const PANEL_TITLE: &str = "Particle Effect";
/// The hint shown while no effect is open and nothing failed.
pub const EMPTY_HINT: &str = "Double-click a .particles effect in the Project panel.";
/// The largest number of particles a field draws.
pub const FIELD_MAX_COUNT: u32 = 262_144;
/// The name of the per-project editor state directory.
const STATE_DIRECTORY_NAME: &str = ".voxel-editor";

/// What the effect panel needs from the editor around it.
pub trait EffectHost {
    /// The asset root effects are addressed relative to.
    fn asset_root(&self) -> PathBuf;
    /// The project root holding the editor state directory.
    fn project_root(&self) -> PathBuf;
    /// Drops the asset library's cached copy of a project-relative file.
    fn forget_asset(&mut self, relative: &str);
    /// Rescans the asset index.
    fn rescan_assets(&mut self);
    /// Rescans the project tree.
    fn rescan_project_tree(&mut self);
    /// Registers the effect with the asset library and reloads it into the
    /// scene's particle world.
    fn publish_effect(&mut self, relative: &str, effect: &ParticleEffect);
    /// Logs a success line to the console.
    fn log_success(&mut self, message: &str);
    /// Logs an error line to the console.
    fn log_error(&mut self, message: &str);
    /// Restarts every preview emitter playing an effect.
    fn restart_previews(&mut self, effect: Guid);
    /// Counts the live particles of every preview emitter playing an effect.
    fn preview_alive(&self, effect: Guid) -> u32;
}

/// The count shown beside the toolbar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewCount {
    /// The particles a field draws at a full amount.
    Field(u32),
    /// The particles alive in the viewport previews.
    Alive(u32),
}

impl PreviewCount {
    /// The text shown for the count.
    pub fn text(self) -> String {
        match self {
            Self::Field(count) => format!("{count} field particles at full amount"),
            Self::Alive(count) => format!("{count} alive in the viewport"),
        }
    }
}

/// What the panel shows in its body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelBody<'a> {
    /// No effect is open; the text explains why.
    Empty(&'a str),
    /// An effect is open.
    Open,
}

/// Counts the particles of a field for an amount ratio.
pub fn field_count(field: &Field, amount_ratio: f32) -> u32 {
    if !field.enabled || amount_ratio.is_nan() || amount_ratio <= 0.0 {
        return 0;
    }
    if field.density.is_nan() || field.density <= 0.0 {
        return 0;
    }
    let volume = field.extents.x * field.extents.y * field.extents.z;
    let wanted = (field.density * volume * amount_ratio.min(1.0)).ceil();
    wanted.min(FIELD_MAX_COUNT as f32) as u32
}

/// The directory holding the editor state of a project.
pub fn project_state_directory(project_root: &Path) -> PathBuf {
    project_root.join(STATE_DIRECTORY_NAME)
}

/// Loads an effect file, taking its identity from its sidecar.
pub fn load_effect(path: &Path) -> Result<ParticleEffect, String> {
    let text = read_text_file(path)?;
    let mut effect = read_particle_text(&text)?;
    effect.id = load_asset_meta(path)?.map_or(Guid::NONE, |meta| meta.id);
    Ok(effect)
}

/// Saves an effect file and its sidecar, keeping the previous contents in the
/// backup directory. Returns the identity stored in the sidecar.
pub fn save_effect(
    effect: &ParticleEffect,
    path: &Path,
    backup_directory: &Path,
) -> Result<Guid, String> {
    replace_file(
        path,
        write_particle_text(effect).as_bytes(),
        Some(backup_directory),
    )?;
    if effect.id.valid() {
        save_asset_meta(
            path,
            &AssetMeta {
                id: effect.id,
                audio_policy: AudioPolicy::Automatic,
            },
            false,
        )?;
        Ok(effect.id)
    } else {
        Ok(ensure_asset_meta(path, false)?.id)
    }
}

/// The open effect of the Particle Effect panel.
#[derive(Debug, Default)]
pub struct ParticleEffectEditor {
    /// Whether the panel is shown.
    visible: bool,
    /// Whether the effect has unsaved edits.
    dirty: bool,
    /// The project-relative path of the open effect, empty when none is open.
    relative: String,
    /// The last load or save error.
    error: String,
    /// The effect another part of the editor asked to open.
    requested: String,
    /// The open effect.
    effect: ParticleEffect,
}

impl ParticleEffectEditor {
    /// Creates an editor with nothing open.
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether the panel is shown.
    pub fn visible(&self) -> bool {
        self.visible
    }

    /// Shows or hides the panel.
    pub fn set_visible(&mut self, visible: bool) {
        self.visible = visible;
    }

    /// Whether the open effect has unsaved edits.
    pub fn dirty(&self) -> bool {
        self.dirty
    }

    /// The project-relative path of the open effect, empty when none is open.
    pub fn relative(&self) -> &str {
        &self.relative
    }

    /// The last load or save error, empty when there is none.
    pub fn error(&self) -> &str {
        &self.error
    }

    /// The open effect.
    pub fn effect(&self) -> &ParticleEffect {
        &self.effect
    }

    /// Asks the panel to open an effect on its next frame and shows it; an empty
    /// path only clears the request.
    pub fn open(&mut self, relative: &str) {
        self.requested = relative.to_owned();
        if !relative.is_empty() {
            self.visible = true;
        }
    }

    /// Loads a pending request, if any, and shows the panel. Returns whether an
    /// effect was loaded.
    pub fn take_request(&mut self, host: &dyn EffectHost) -> bool {
        if self.requested.is_empty() {
            return false;
        }
        let relative = std::mem::take(&mut self.requested);
        self.load(host, &relative);
        self.visible = true;
        true
    }

    /// What the body of the panel shows.
    pub fn body(&self) -> PanelBody<'_> {
        if !self.relative.is_empty() {
            return PanelBody::Open;
        }
        if self.error.is_empty() {
            PanelBody::Empty(EMPTY_HINT)
        } else {
            PanelBody::Empty(&self.error)
        }
    }

    /// Loads an effect from the project, recording the error and closing the
    /// effect on failure.
    pub fn load(&mut self, host: &dyn EffectHost, relative: &str) {
        self.error.clear();
        self.dirty = false;
        self.relative = relative.to_owned();
        self.effect = ParticleEffect::default();
        match load_effect(&host.asset_root().join(relative)) {
            Ok(effect) => self.effect = effect,
            Err(problem) => {
                self.error = problem;
                self.relative.clear();
            }
        }
    }

    /// Registers the edited effect with the asset library and reloads it into
    /// the scene's particle world; nothing happens without an open effect that
    /// has an identity.
    pub fn publish(&self, host: &mut dyn EffectHost) {
        if self.relative.is_empty() || !self.effect.id.valid() {
            return;
        }
        host.publish_effect(&self.relative, &self.effect);
    }

    /// Saves the effect, rescans assets, logs the outcome and republishes it.
    pub fn save(&mut self, host: &mut dyn EffectHost) {
        if self.relative.is_empty() {
            return;
        }
        let path = host.asset_root().join(&self.relative);
        let backup = project_state_directory(&host.project_root());
        match save_effect(&self.effect, &path, &backup) {
            Ok(_) => {
                host.forget_asset(&self.relative);
                host.rescan_assets();
                host.rescan_project_tree();
                self.dirty = false;
                host.log_success(&format!("Saved {}", self.relative));
                self.publish(host);
            }
            Err(problem) => {
                host.log_error(&problem);
                self.error = problem;
            }
        }
    }

    /// Reloads the open effect from disk and republishes it.
    pub fn revert(&mut self, host: &mut dyn EffectHost) {
        let relative = self.relative.clone();
        host.forget_asset(&relative);
        self.load(host, &relative);
        self.publish(host);
    }

    /// Restarts the preview emitters playing the open effect.
    pub fn restart(&self, host: &mut dyn EffectHost) {
        if self.effect.id.valid() {
            host.restart_previews(self.effect.id);
        }
    }

    /// The count shown beside the toolbar: field particles for a field effect,
    /// otherwise the live particles of the previews.
    pub fn preview_count(&self, host: &dyn EffectHost) -> PreviewCount {
        self.count_with(|effect| host.preview_alive(effect))
    }

    /// The count shown beside the toolbar, given how to count the live
    /// particles of the previews playing an effect.
    pub fn count_with(&self, alive: impl FnOnce(Guid) -> u32) -> PreviewCount {
        if self.effect.field.enabled {
            PreviewCount::Field(field_count(&self.effect.field, 1.0))
        } else {
            PreviewCount::Alive(alive(self.effect.id))
        }
    }

    /// The problems of the open effect, each as a sentence.
    pub fn problems(&self) -> Vec<String> {
        validate_particle(&self.effect)
    }

    /// Applies an edit to the open effect. When it changed the effect, the
    /// effect becomes dirty and is published. Returns whether it changed.
    pub fn edit(
        &mut self,
        host: &mut dyn EffectHost,
        change: impl FnOnce(&mut ParticleEffect),
    ) -> bool {
        let before = self.effect.clone();
        change(&mut self.effect);
        if self.effect == before {
            return false;
        }
        self.dirty = true;
        self.publish(host);
        true
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    /// A host recording what the panel asks of it.
    #[derive(Default)]
    struct Recorder {
        /// The asset root.
        root: PathBuf,
        /// The project-relative paths forgotten.
        forgotten: Vec<String>,
        /// The number of asset rescans.
        asset_scans: u32,
        /// The number of tree rescans.
        tree_scans: u32,
        /// The paths published.
        published: Vec<String>,
        /// The success lines logged.
        successes: Vec<String>,
        /// The error lines logged.
        errors: Vec<String>,
        /// The restarted effects.
        restarted: Vec<Guid>,
        /// The alive count reported.
        alive: u32,
    }

    impl EffectHost for Recorder {
        /// The recorded root.
        fn asset_root(&self) -> PathBuf {
            self.root.clone()
        }

        /// The same root.
        fn project_root(&self) -> PathBuf {
            self.root.clone()
        }

        /// Records the path.
        fn forget_asset(&mut self, relative: &str) {
            self.forgotten.push(relative.to_owned());
        }

        /// Counts the scan.
        fn rescan_assets(&mut self) {
            self.asset_scans += 1;
        }

        /// Counts the scan.
        fn rescan_project_tree(&mut self) {
            self.tree_scans += 1;
        }

        /// Records the path.
        fn publish_effect(&mut self, relative: &str, _effect: &ParticleEffect) {
            self.published.push(relative.to_owned());
        }

        /// Records the line.
        fn log_success(&mut self, message: &str) {
            self.successes.push(message.to_owned());
        }

        /// Records the line.
        fn log_error(&mut self, message: &str) {
            self.errors.push(message.to_owned());
        }

        /// Records the effect.
        fn restart_previews(&mut self, effect: Guid) {
            self.restarted.push(effect);
        }

        /// Reports the preset count.
        fn preview_alive(&self, _effect: Guid) -> u32 {
            self.alive
        }
    }

    /// Makes an empty scratch directory under the build directory.
    fn scratch(name: &str) -> PathBuf {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../build/scratch/particle_editor")
            .join(name);
        let _ = fs::remove_dir_all(&root);
        assert!(fs::create_dir_all(&root).is_ok());
        root
    }

    /// Writes a default effect with a sidecar at a path.
    fn create_effect(path: &Path) {
        assert!(
            replace_file(
                path,
                write_particle_text(&ParticleEffect::default()).as_bytes(),
                None
            )
            .is_ok()
        );
        assert!(ensure_asset_meta(path, false).is_ok());
    }

    /// Opening a request shows the panel, an empty request only clears it.
    #[test]
    fn open_shows_the_panel() {
        let mut editor = ParticleEffectEditor::new();
        editor.set_visible(false);
        editor.open("fx/sparks.particles");
        assert!(editor.visible());
        editor.set_visible(false);
        editor.open("");
        assert!(!editor.visible());
        let host = Recorder::default();
        assert!(!editor.take_request(&host));
    }

    /// A created effect loads with an identity and its sidecar.
    #[test]
    fn created_effect_loads_with_identity() {
        let root = scratch("create");
        let path = root.join("smoke.particles");
        create_effect(&path);
        assert!(root.join("smoke.particles.meta").exists());
        let loaded = load_effect(&path);
        assert!(loaded.is_ok_and(|effect| effect.id.valid()));
        let _ = fs::remove_dir_all(&root);
    }

    /// A failed load records the error and closes the effect.
    #[test]
    fn failed_load_shows_the_error() {
        let root = scratch("missing");
        let host = Recorder {
            root: root.clone(),
            ..Recorder::default()
        };
        let mut editor = ParticleEffectEditor::new();
        assert_eq!(editor.body(), PanelBody::Empty(EMPTY_HINT));
        editor.load(&host, "none.particles");
        assert!(editor.relative().is_empty());
        assert!(!editor.error().is_empty());
        assert_eq!(editor.body(), PanelBody::Empty(editor.error()));
        let _ = fs::remove_dir_all(&root);
    }

    /// Editing marks the effect dirty and publishes; saving clears the flag.
    #[test]
    fn edit_save_and_revert() {
        let root = scratch("session");
        create_effect(&root.join("fx.particles"));
        let mut host = Recorder {
            root: root.clone(),
            ..Recorder::default()
        };
        let mut editor = ParticleEffectEditor::new();
        editor.open("fx.particles");
        assert!(editor.take_request(&host));
        assert_eq!(editor.body(), PanelBody::Open);
        assert!(!editor.dirty());
        assert!(!editor.edit(&mut host, |effect| effect.amount = 16));
        assert!(host.published.is_empty());
        assert!(editor.edit(&mut host, |effect| effect.amount = 40));
        assert!(editor.dirty());
        assert_eq!(host.published, vec!["fx.particles"]);
        editor.save(&mut host);
        assert!(!editor.dirty());
        assert_eq!(host.successes, vec!["Saved fx.particles"]);
        assert_eq!(host.asset_scans, 1);
        assert_eq!(host.tree_scans, 1);
        assert_eq!(host.published.len(), 2);
        assert!(editor.edit(&mut host, |effect| effect.amount = 5));
        editor.revert(&mut host);
        assert!(!editor.dirty());
        assert_eq!(editor.effect().amount, 40);
        assert_eq!(host.forgotten, vec!["fx.particles", "fx.particles"]);
        let _ = fs::remove_dir_all(&root);
    }

    /// Restart and counts depend on identity and field mode.
    #[test]
    fn counts_and_restart() {
        let root = scratch("counts");
        create_effect(&root.join("fx.particles"));
        let mut host = Recorder {
            root: root.clone(),
            alive: 7,
            ..Recorder::default()
        };
        let mut editor = ParticleEffectEditor::new();
        editor.load(&host, "fx.particles");
        assert_eq!(editor.preview_count(&host), PreviewCount::Alive(7));
        assert_eq!(
            editor.preview_count(&host).text(),
            "7 alive in the viewport"
        );
        editor.restart(&mut host);
        assert_eq!(host.restarted, vec![editor.effect().id]);
        editor.edit(&mut host, |effect| {
            effect.field.enabled = true;
            effect.field.density = 2.0;
            effect.field.extents = voxel_math::Vec3::new(2.0, 2.0, 1.0);
        });
        assert_eq!(editor.preview_count(&host), PreviewCount::Field(8));
        assert!(editor.problems().len() < 4);
        let _ = fs::remove_dir_all(&root);
    }

    /// The field count follows the engine rule and its cap.
    #[test]
    fn field_count_rules() {
        let mut field = Field::default();
        assert_eq!(field_count(&field, 1.0), 0);
        field.enabled = true;
        field.density = 1.0;
        field.extents = voxel_math::Vec3::new(10.0, 10.0, 10.0);
        assert_eq!(field_count(&field, 0.5), 500);
        assert_eq!(field_count(&field, 5.0), 1000);
        assert_eq!(field_count(&field, 0.0), 0);
        field.density = 1024.0;
        field.extents = voxel_math::Vec3::new(256.0, 256.0, 256.0);
        assert_eq!(field_count(&field, 1.0), FIELD_MAX_COUNT);
    }
}
