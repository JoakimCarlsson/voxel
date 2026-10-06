//! What the Particle Effect panel keeps between frames: the open effect, the
//! state of its widgets, which sections and curves are expanded, and the host
//! that connects the effect to the editor around it.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use voxel_document::{Guid, ParticleEffect};
use voxel_gui::{ColorState, ComboState, DragState, MenuState, ScrollHandle, States, scroll_state};

use super::effect::{EffectHost, PANEL_ID, ParticleEffectEditor};
use super::gradient_widget::GradientUi;
use super::table::{ParameterId, Section};
use crate::app::state::EditorState;

/// The curve a curve editor edits.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum CurveSlot {
    /// The lifetime curve of a randomised parameter.
    Parameter(ParameterId),
    /// The alpha over the particle's life.
    Alpha,
}

/// The gradient a gradient editor edits.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum GradientSlot {
    /// The colour over the particle's life.
    Life,
    /// The colour a particle is born with.
    Initial,
}

/// The states of the widgets of the panel, by name.
#[derive(Default)]
pub struct Handles {
    /// Drag values and sliders.
    pub drags: States<DragState>,
    /// Combo boxes.
    pub combos: States<ComboState>,
    /// Colour editors.
    pub colors: States<ColorState>,
    /// Context menus.
    pub menus: States<MenuState>,
}

/// Everything the panel keeps.
pub struct PanelState {
    /// The open effect.
    pub editor: ParticleEffectEditor,
    /// The states of the widgets.
    pub handles: Handles,
    /// The sections the user opened or closed; the others use their default.
    pub sections: HashMap<Section, bool>,
    /// The parameters whose curve editor is expanded.
    pub open_curves: HashSet<ParameterId>,
    /// The point being dragged in each curve editor.
    pub curve_drags: HashMap<CurveSlot, Option<usize>>,
    /// The selection and drag of each gradient editor.
    pub gradients: HashMap<GradientSlot, GradientUi>,
    /// The scroll position of the panel body.
    pub scroll: ScrollHandle,
    /// The project revision the open effect belongs to.
    pub revision: u64,
}

impl PanelState {
    /// A panel with nothing open and hidden.
    fn new() -> Self {
        Self {
            editor: ParticleEffectEditor::new(),
            handles: Handles::default(),
            sections: HashMap::new(),
            open_curves: HashSet::new(),
            curve_drags: HashMap::new(),
            gradients: HashMap::new(),
            scroll: scroll_state(),
            revision: 0,
        }
    }

    /// Whether a section is expanded.
    pub fn section_open(&self, section: Section) -> bool {
        self.sections
            .get(&section)
            .copied()
            .unwrap_or_else(|| section.default_open())
    }
}

thread_local! {
    /// The panel's state; the interface runs on one thread.
    static STATE: RefCell<PanelState> = RefCell::new(PanelState::new());
}

/// Runs a function on the panel's state.
pub fn with_panel<R>(action: impl FnOnce(&mut PanelState) -> R) -> R {
    STATE.with(|state| action(&mut state.borrow_mut()))
}

/// Whether the panel is shown.
pub fn panel_visible() -> bool {
    with_panel(|panel| panel.editor.visible())
}

/// Shows or hides the panel.
pub fn set_panel_visible(visible: bool) {
    with_panel(|panel| panel.editor.set_visible(visible));
}

/// Forgets the open effect, as when another project opens.
pub fn close_effect() {
    with_panel(|panel| *panel = PanelState::new());
}

/// Opens a `.particles` file in the panel, showing the panel and bringing its
/// tab forward. An empty path does nothing.
pub fn open_effect(state: &mut EditorState, relative: &str) {
    if relative.is_empty() {
        return;
    }
    let panel_id = voxel_gui::PanelId::new(PANEL_ID);
    state.dock.reopen(&panel_id);
    state.dock.activate(&panel_id);
    let revision = state.context.project_revision;
    let mut host = StateHost { state };
    with_panel(|panel| {
        panel.revision = revision;
        panel.editor.open(relative);
        panel.editor.take_request(&host);
        panel.editor.publish(&mut host);
    });
}

/// Restarts the preview emitters playing an effect.
pub fn restart_previews(state: &mut EditorState, effect: Guid) {
    state.session.stage.restart_particle_previews(effect);
}

/// The editor around the panel, as the open effect sees it.
pub struct StateHost<'a> {
    /// The editor state.
    pub state: &'a mut EditorState,
}

impl EffectHost for StateHost<'_> {
    /// The asset root of the open project.
    fn asset_root(&self) -> PathBuf {
        self.state.context.assets.root().to_path_buf()
    }

    /// The root of the open project.
    fn project_root(&self) -> PathBuf {
        self.state.context.project_root.clone()
    }

    /// Drops the asset library's copy of a file.
    fn forget_asset(&mut self, relative: &str) {
        self.state.context.assets.forget(relative);
    }

    /// Walks the asset root again.
    fn rescan_assets(&mut self) {
        self.state.context.assets.rescan();
    }

    /// Walks the project tree again.
    fn rescan_project_tree(&mut self) {
        self.state.context.project_tree.scan();
    }

    /// Registers the effect with the library and reloads the previews.
    fn publish_effect(&mut self, relative: &str, effect: &ParticleEffect) {
        let Some(library) = self.state.context.assets.library_mut() else {
            return;
        };
        if library
            .add_particle_effect(relative, effect.clone())
            .is_ok()
        {
            self.state
                .session
                .stage
                .reload_particle_effect(library, effect.id, effect);
        }
    }

    /// Writes a success line to the console.
    fn log_success(&mut self, message: &str) {
        self.state.context.console.success(message);
    }

    /// Writes an error line to the console.
    fn log_error(&mut self, message: &str) {
        self.state.context.console.error(message);
    }

    /// Restarts the previews playing the effect.
    fn restart_previews(&mut self, effect: Guid) {
        self.state.session.stage.restart_particle_previews(effect);
    }

    /// Counts the particles alive in the previews playing the effect.
    fn preview_alive(&self, effect: Guid) -> u32 {
        self.state.session.stage.alive_particles(effect)
    }
}
