//! The application end to end without a window: the layout around the
//! viewport, messages, panels, actions, and a capture when a device exists.

use std::any::Any;

use voxel_authoring::document::DocumentKind;
use voxel_document::{ProjectSettings, SceneAsset, write_scene_text};
use voxel_gui::{Gui, Size, Theme};

use super::actions::EditorAction;
use super::editor::EditorApp;
use super::host::{HostError, run_capture};
use super::layout;
use super::message::Message;
use super::options::Options;
use super::state::{EditorState, HostFacts};
use crate::panels::registry::{PanelEntry, Slot, View};
use crate::panels::{self, Custom};
use crate::testing::ScratchDirectory;

/// An editor with no project and one empty scene, not persisting anything.
fn editor() -> EditorApp {
    let mut app = EditorApp::new(&Options::default(), false);
    app.start(None);
    app
}

/// The state of an editor with no project and one empty scene.
pub fn editor_state() -> EditorState {
    editor().state
}

/// Builds the interface once at a window size.
fn build(app: &mut EditorApp, gui: &mut Gui<Message>, size: Size) {
    app.state.theme = gui.theme().clone();
    gui.frame(size, 1.0, |_| layout::root(&app.state));
}

/// The columns leave a hole for the viewport between them.
#[test]
fn the_viewport_hole_sits_between_the_columns() {
    let mut app = editor();
    let mut gui = Gui::<Message>::new(Theme::default());
    build(&mut app, &mut gui, Size::new(1600.0, 900.0));
    let area = app.state.viewport.bounds_cell().get();
    assert!(area.left() >= 230.0 && area.left() <= 300.0);
    assert!(area.right() >= 1150.0 && area.right() <= 1260.0);
    assert!(area.top() > 30.0);
    assert!(area.bottom() < 880.0);
    assert!(area.height() > 400.0);
}

/// Hiding a panel's slot widens the hole.
#[test]
fn hiding_the_side_panels_widens_the_viewport() {
    let mut app = editor();
    let mut gui = Gui::<Message>::new(Theme::default());
    build(&mut app, &mut gui, Size::new(1600.0, 900.0));
    let narrow = app.state.viewport.bounds_cell().get();
    for panel in ["inspector", "hierarchy", "project"] {
        app.update(Message::SetPanelVisible {
            panel,
            visible: false,
        });
    }
    build(&mut app, &mut gui, Size::new(1600.0, 900.0));
    let wide = app.state.viewport.bounds_cell().get();
    assert!(wide.width() > narrow.width() + 500.0);
    assert!(wide.left() < 10.0);
}

/// Actions create and close documents, and the queue runs in order.
#[test]
fn actions_edit_the_document_list() {
    let mut app = editor();
    assert_eq!(app.state.context.documents.len(), 1);
    app.update(Message::action(EditorAction::NewPrefab));
    assert_eq!(app.state.context.documents.len(), 2);
    assert_eq!(
        app.state
            .context
            .documents
            .current()
            .map(|document| document.kind()),
        Some(DocumentKind::Prefab)
    );
    app.update(Message::action(EditorAction::CloseDocument));
    assert_eq!(app.state.context.documents.len(), 1);
    app.state.context.actions.request_plain(EditorAction::NewUi);
    app.state
        .context
        .actions
        .request_plain(EditorAction::NewScene);
    app.run_actions();
    assert_eq!(app.state.context.documents.len(), 3);
}

/// Adding an entity creates one undo entry, selects it, and undo removes it.
#[test]
fn add_entity_selects_and_undoes() {
    let mut app = editor();
    let count = |app: &EditorApp| {
        app.state
            .context
            .documents
            .current()
            .map_or(0, |document| document.content().entities.len())
    };
    let before = count(&app);
    app.update(Message::action_with(EditorAction::AddEntity, ""));
    assert_eq!(count(&app), before + 1);
    let document = app.state.context.documents.current().expect("document");
    assert!(app.state.rename_request.is_some());
    assert_eq!(
        Some(document.selection().primary()),
        app.state.rename_request
    );
    app.update(Message::action(EditorAction::Undo));
    assert_eq!(count(&app), before);
    app.update(Message::action(EditorAction::Redo));
    assert_eq!(count(&app), before + 1);
}

/// The tool actions drive the viewport and Stop returns to the scene view.
#[test]
fn view_actions_drive_the_viewport() {
    use crate::viewport::CentreView;
    use crate::viewport::transform_gizmo::{GizmoMode, GizmoSpace};
    let mut app = editor();
    app.update(Message::action(EditorAction::ToolRotate));
    assert_eq!(app.state.viewport.mode(), GizmoMode::Rotate);
    app.update(Message::action(EditorAction::ToolSelect));
    assert_eq!(app.state.viewport.mode(), GizmoMode::Select);
    app.update(Message::action(EditorAction::ToggleLocalSpace));
    assert_eq!(app.state.viewport.space(), GizmoSpace::Local);
    app.state.viewport.set_centre(CentreView::Game);
    app.update(Message::action(EditorAction::StopGame));
    assert_eq!(app.state.viewport.centre(), CentreView::Scene);
}

/// Quit asks the host to exit.
#[test]
fn quit_is_requested() {
    let mut app = editor();
    assert!(!app.quit_requested());
    app.update(Message::action(EditorAction::Quit));
    assert!(app.quit_requested());
}

/// Viewport messages change settings and the game view.
#[test]
fn viewport_messages_apply() {
    use crate::viewport::ui::Message as ViewportMessage;
    let mut app = editor();
    let grid = app.state.context.settings.show_grid;
    app.update(Message::Viewport(ViewportMessage::SetGrid(!grid)));
    assert_eq!(app.state.context.settings.show_grid, !grid);
    let fov = app.state.viewport.control().fov_degrees();
    app.update(Message::Viewport(ViewportMessage::AdjustFov(10.0)));
    assert!((app.state.viewport.control().fov_degrees() - fov - 10.0).abs() < 1e-4);
    app.update(Message::Viewport(ViewportMessage::SetResolution(
        usize::MAX,
    )));
    assert_eq!(
        app.state.viewport.game_settings().resolution,
        crate::viewport::game_view::game_resolutions().len() as i32 - 1
    );
    app.update(Message::Viewport(ViewportMessage::SetZoom(100.0)));
    assert!(
        (app.state.viewport.game_settings().zoom - crate::viewport::game_view::MAX_GAME_ZOOM).abs()
            < 1e-6
    );
}

/// Activating a tab shows that panel, and Reset Layout puts the default back.
#[test]
fn dock_tabs_activate_and_reset() {
    use voxel_gui::{DockMsg, PanelId};
    let mut app = editor();
    let console = PanelId::new("console");
    let group = app.state.dock.group_of(&console).expect("console docked");
    assert_eq!(app.state.dock.active_panel(group), Some(&console));
    app.update(Message::Dock(DockMsg::Activate(PanelId::new("profiler"))));
    assert_eq!(
        app.state.dock.active_panel(group),
        Some(&PanelId::new("profiler"))
    );
    app.update(Message::Dock(DockMsg::Close(PanelId::new("profiler"))));
    assert!(!app.state.context.settings.show_profiler);
    app.update(Message::action(EditorAction::ResetLayout));
    assert_eq!(app.state.dock.active_panel(group), Some(&console));
    app.tick(HostFacts::default());
    assert!(app.state.dock.is_visible(&PanelId::new("inspector")));
}

/// The Animation panel starts closed, the View menu message opens it, and
/// asking for a clip brings it forward.
#[test]
fn animation_panel_opens_on_demand() {
    use voxel_gui::PanelId;
    let mut app = editor();
    let animation = PanelId::new("animation");
    assert!(!app.state.dock.is_visible(&animation));
    app.update(Message::SetPanelVisible {
        panel: "animation",
        visible: true,
    });
    assert!(app.state.dock.is_visible(&animation));
    app.update(Message::SetPanelVisible {
        panel: "animation",
        visible: false,
    });
    assert!(!app.state.dock.is_visible(&animation));
    crate::subsystems::animation::panel::open_clip(&mut app.state, "anims/none.anim");
    app.tick(HostFacts::default());
    assert!(app.state.dock.is_visible(&animation));
}

/// Shortcuts do nothing while a dialog is open.
#[test]
fn dialogs_hold_the_shortcuts() {
    use voxel_window::{Modifiers, PhysicalKey};
    let mut app = editor();
    app.state.shell.settings_open = true;
    app.state.input.observe_key(
        &voxel_window::Event {
            kind: voxel_window::EventKind::Key,
            key: PhysicalKey::N,
            pressed: true,
            modifiers: Modifiers(Modifiers::CONTROL),
            ..voxel_window::Event::default()
        },
        false,
    );
    let before = app.state.context.documents.len();
    app.tick(HostFacts::default());
    assert_eq!(app.state.context.documents.len(), before);
}

/// Closing a modified document asks first; Discard closes it and Cancel keeps
/// it.
#[test]
fn closing_a_modified_document_prompts() {
    use crate::app::dialogs::{Prompt, PromptAnswer};
    let mut app = editor();
    app.update(Message::action_with(EditorAction::AddEntity, ""));
    assert!(
        app.state
            .context
            .documents
            .current()
            .is_some_and(|document| document.modified())
    );
    app.update(Message::action(EditorAction::CloseDocument));
    assert_eq!(app.state.shell.prompt, Some(Prompt::CloseDocument(0)));
    assert_eq!(app.state.context.documents.len(), 1);
    app.update(Message::Prompt(PromptAnswer::Cancel));
    assert!(app.state.shell.prompt.is_none());
    assert_eq!(app.state.context.documents.len(), 1);
    app.update(Message::action(EditorAction::Quit));
    assert_eq!(app.state.shell.prompt, Some(Prompt::Quit));
    assert!(!app.quit_requested());
    app.update(Message::Prompt(PromptAnswer::Discard));
    assert!(app.quit_requested());
}

/// Discarding a close removes the document.
#[test]
fn discarding_closes_the_document() {
    use crate::app::dialogs::PromptAnswer;
    let mut app = editor();
    app.update(Message::action_with(EditorAction::AddEntity, ""));
    app.update(Message::CloseDocumentAt(0));
    app.update(Message::Prompt(PromptAnswer::Discard));
    assert!(app.state.context.documents.is_empty());
}

/// Document tabs select and cycle, wrapping, but not while navigating.
#[test]
fn documents_cycle_with_the_tab_shortcuts() {
    let mut app = editor();
    app.update(Message::action(EditorAction::NewPrefab));
    app.update(Message::action(EditorAction::NewScene));
    assert_eq!(app.state.context.documents.current_index(), 2);
    app.update(Message::CycleDocument(1));
    assert_eq!(app.state.context.documents.current_index(), 0);
    app.update(Message::CycleDocument(-1));
    assert_eq!(app.state.context.documents.current_index(), 2);
    app.update(Message::SelectDocument(1));
    assert_eq!(app.state.context.documents.current_index(), 1);
}

/// The Allow attached sessions toggle changes the setting and the session.
#[test]
fn attach_toggle_updates_the_session() {
    let mut app = editor();
    app.update(Message::SetAllowAttach(true));
    assert!(app.state.context.settings.allow_attach);
    assert!(app.state.context.session.allowed());
    app.update(Message::SetAllowAttach(false));
    assert!(!app.state.context.settings.allow_attach);
    assert!(!app.state.context.session.allowed());
}

/// Settings messages change the settings the theme reads.
#[test]
fn settings_dialog_changes_the_theme_inputs() {
    use crate::app::dialogs::SettingsMessage;
    use crate::app::settings::AccentColor;
    let mut app = editor();
    app.update(Message::ShowSettings(true));
    assert!(app.state.shell.settings_open);
    app.update(Message::Settings(SettingsMessage::Accent(
        AccentColor::Blue,
    )));
    app.update(Message::Settings(SettingsMessage::Font(18.0)));
    let theme = crate::app::theme::theme_for(&app.state.context.settings);
    assert_eq!(theme.accent_choice, voxel_gui::Accent::Blue);
    assert!(theme.type_scale.body > voxel_gui::TypeScale::default().body);
}

/// Every dialog builds into the window without leaving the tree unpainted.
#[test]
fn dialogs_paint_over_the_window() {
    let mut app = editor();
    let mut gui = Gui::<Message>::new(Theme::default());
    app.update(Message::ShowSettings(true));
    build(&mut app, &mut gui, Size::new(1600.0, 900.0));
    assert!(!gui.overlay_rects().is_empty());
    app.update(Message::ShowSettings(false));
    app.update(Message::ShowProjectSettings(true));
    build(&mut app, &mut gui, Size::new(1600.0, 900.0));
    assert!(!gui.overlay_rects().is_empty());
    app.update(Message::ShowProjectSettings(false));
    app.update(Message::ShowPublish(true));
    build(&mut app, &mut gui, Size::new(1600.0, 900.0));
    assert!(!gui.overlay_rects().is_empty());
    app.update(Message::ShowPublish(false));
    app.state.shell.prompt = Some(crate::app::dialogs::Prompt::Quit);
    build(&mut app, &mut gui, Size::new(1600.0, 900.0));
    assert!(!gui.overlay_rects().is_empty());
}

/// A panel registered later receives the payloads sent to it.
#[test]
fn custom_panels_receive_their_payloads() {
    /// A panel body with nothing in it.
    fn empty_view(_state: &EditorState) -> View {
        Box::new(voxel_gui::Empty)
    }
    /// Logs the number the payload carries.
    fn log_number(state: &mut EditorState, payload: &dyn Any) {
        if let Some(number) = payload.downcast_ref::<u32>() {
            state.context.console.info(format!("number {number}"));
        }
    }
    let mut app = editor();
    app.state.panels.add(
        PanelEntry::new(
            "custom",
            "Custom",
            voxel_gui::icons::ENTITY,
            Slot::Right,
            empty_view,
        )
        .with_update(log_number),
    );
    app.update(Custom::message("custom", 7_u32));
    app.update(Custom::message("missing", 7_u32));
    let logged = app
        .state
        .context
        .console
        .lines()
        .iter()
        .filter(|line| line.text == "number 7")
        .count();
    assert_eq!(logged, 1);
}

/// The hierarchy placeholder selects through its message.
#[test]
fn hierarchy_messages_select() {
    let mut app = editor();
    app.update(Message::action_with(EditorAction::AddEntity, ""));
    let node = app
        .state
        .context
        .documents
        .current()
        .expect("document")
        .selection()
        .primary();
    app.state
        .context
        .documents
        .current_mut()
        .expect("document")
        .selection_mut()
        .clear();
    app.update(Message::Panel(panels::Message::Hierarchy(
        panels::hierarchy::Message::Click {
            node,
            modifiers: voxel_gui::Modifiers::default(),
        },
    )));
    assert_eq!(
        app.state
            .context
            .documents
            .current()
            .expect("document")
            .selection()
            .primary(),
        node
    );
}

/// The console message empties the log.
#[test]
fn console_message_clears() {
    let mut app = editor();
    app.state.context.console.info("something");
    app.update(Message::Panel(panels::Message::Console(
        panels::console::Message::Clear,
    )));
    assert!(app.state.context.console.lines().is_empty());
}

/// A tick syncs the preview, so an added entity is realized on the stage.
#[test]
fn ticks_realize_the_document_on_the_stage() {
    let mut app = editor();
    app.update(Message::action_with(EditorAction::AddEntity, ""));
    app.tick(HostFacts::default());
    let node = app
        .state
        .context
        .documents
        .current()
        .expect("document")
        .selection()
        .primary();
    assert!(app.state.session.preview.entity_for(node).is_some());
}

/// The panels offer every built-in slot.
#[test]
fn every_slot_has_a_panel() {
    let app = editor();
    let settings = &app.state.context.settings;
    for slot in [Slot::Left, Slot::Right, Slot::Bottom] {
        assert!(app.state.panels.visible_in(slot, settings).next().is_some());
    }
}

/// A project on disk with a scene of one entity.
fn project() -> ScratchDirectory {
    let directory = ScratchDirectory::new("capture");
    let root = directory.path().join("project");
    std::fs::create_dir_all(root.join("scenes")).expect("scenes directory");
    let settings = ProjectSettings {
        name: "Capture".to_owned(),
        startup_scene: "scenes/main.scene".to_owned(),
        ..ProjectSettings::default()
    };
    assert!(voxel_project::save_project(&root, &settings));
    let mut asset = SceneAsset::default();
    asset
        .content
        .entities
        .push(voxel_authoring::document::make_entity("Thing"));
    std::fs::write(root.join("scenes/main.scene"), write_scene_text(&asset)).expect("scene");
    directory
}

/// A capture of a project writes a PNG of the requested size, when a device
/// exists.
#[test]
fn capture_writes_a_png_when_a_device_exists() {
    let directory = project();
    let output = directory.path().join("shot.png");
    let options = Options {
        project: directory.path().join("project"),
        size: (640, 360),
        frames: 3,
        scale: 1.0,
        select: "Thing".to_owned(),
        ..Options::default()
    };
    match run_capture(&options, &output) {
        Ok(()) => {
            let bytes = std::fs::read(&output).expect("png");
            assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
            assert_eq!(
                u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]),
                640
            );
            assert_eq!(
                u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]),
                360
            );
        }
        Err(HostError::Render(_)) => {}
        Err(problem) => panic!("capture failed: {problem}"),
    }
}
