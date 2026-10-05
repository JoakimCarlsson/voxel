//! Tests of the canvas overlay over a real stage: selecting, dragging a
//! control, dragging a guide from a ruler and applying a preset.

use std::path::PathBuf;

use voxel_authoring::document::{Command, DocumentChange, DocumentKind};
use voxel_document::Guid;
use voxel_document::builtin_schema::UI_PANEL;
use voxel_gui::{Accent, Rect, Theme};

use super::layout::{layout_of, preset_choices, write_layout};
use super::overlay::{CanvasFrame, UiCanvas};
use super::preview::UiPreview;
use crate::app::assets::typed_library;
use crate::app::context::EditorContext;
use crate::app::subsystem::OverlayInput;
use crate::preview::session::PreviewSession;

/// The viewport the tests draw in; the project resolution is 1280 by 720.
fn area() -> Rect {
    Rect::from_xywh(0.0, 0.0, 1280.0, 720.0)
}

/// Everything a frame of the overlay needs.
struct Rig {
    /// The editor state.
    context: EditorContext,
    /// The stage and the realized document.
    session: PreviewSession,
    /// Keeps the interface laid out.
    preview: UiPreview,
    /// The overlay.
    canvas: UiCanvas,
    /// The look.
    theme: Theme,
    /// The panel added.
    panel: Guid,
}

impl Rig {
    /// A UI document with one panel at 100, 100 to 300, 200.
    fn new() -> Self {
        let mut context = EditorContext::with_asset_factory(typed_library);
        context.documents.create(DocumentKind::Ui);
        let panel = context.add_entity(UI_PANEL, false).expect("panel");
        {
            let document = context.documents.current_mut().expect("document");
            document.set_path(PathBuf::from("scratch/ui/test.ui"));
            let before = document
                .content()
                .find_entity(panel)
                .expect("entity")
                .clone();
            let mut after = before.clone();
            for component in &mut after.components {
                let mut layout = layout_of(component);
                layout.anchors = [0.0; 4];
                layout.offsets = [100.0, 100.0, 300.0, 200.0];
                write_layout(component, &layout, "custom");
            }
            document.apply(Command::set_entity(
                before,
                after,
                "Place",
                DocumentChange::Node,
            ));
            document.history_mut().mark_saved();
        }
        Self {
            context,
            session: PreviewSession::new(),
            preview: UiPreview::new(),
            canvas: UiCanvas::new(),
            theme: Theme::dark(Accent::Amber),
            panel,
        }
    }

    /// Runs one frame of the overlay with the pointer state.
    fn frame(&mut self, input: OverlayInput) -> CanvasFrame {
        self.session.sync(&mut self.context);
        self.preview
            .update(&mut self.session.stage, area(), (1280, 720));
        self.canvas.update(
            &mut self.context,
            &self.session.stage,
            &self.session.preview,
            &self.theme,
            area(),
            &input,
        )
    }

    /// The offsets of the panel's layout.
    fn offsets(&self) -> [f32; 4] {
        let document = self.context.documents.current().expect("document");
        let entity = document.content().find_entity(self.panel).expect("entity");
        layout_of(&entity.components[0]).offsets
    }
}

/// An input with the pointer somewhere.
fn at(x: f32, y: f32) -> OverlayInput {
    OverlayInput {
        pointer: [x, y],
        hovered: true,
        ..OverlayInput::default()
    }
}

/// A press, a hold and a release of the primary button.
fn press(x: f32, y: f32) -> OverlayInput {
    OverlayInput {
        pressed: true,
        down: true,
        ..at(x, y)
    }
}

/// The button held.
fn hold(x: f32, y: f32) -> OverlayInput {
    OverlayInput {
        down: true,
        ..at(x, y)
    }
}

/// A press on a control selects it and takes the pointer.
#[test]
fn a_press_selects_the_control_under_the_pointer() {
    let mut rig = Rig::new();
    let idle = rig.frame(at(700.0, 500.0));
    assert!(idle.info.active);
    assert!(!idle.consumed);
    assert!(!idle.commands.is_empty());

    let frame = rig.frame(press(150.0, 150.0));
    assert!(frame.consumed);
    let document = rig.context.documents.current().expect("document");
    assert_eq!(document.selection().primary(), rig.panel);
}

/// Dragging the body moves the control and ends as one undo entry.
#[test]
fn dragging_the_body_commits_one_move() {
    let mut rig = Rig::new();
    rig.frame(press(150.0, 150.0));
    rig.frame(at(150.0, 150.0));
    let frame = rig.frame(press(200.0, 150.0));
    assert!(frame.consumed);
    assert!(rig.canvas.dragging());
    rig.frame(hold(240.0, 170.0));
    let during = rig.offsets();
    assert!((during[0] - 140.0).abs() < 0.5, "{during:?}");
    assert!((during[1] - 120.0).abs() < 0.5, "{during:?}");
    assert!((during[2] - 340.0).abs() < 0.5, "{during:?}");
    rig.frame(at(240.0, 170.0));
    assert!(!rig.canvas.dragging());
    let document = rig.context.documents.current().expect("document");
    assert_eq!(document.history().undo_name(), "Move Control");
    let moved = rig.offsets();
    assert!((moved[0] - 140.0).abs() < 0.5);
    let document = rig.context.documents.current_mut().expect("document");
    document.undo();
    assert!((rig.offsets()[0] - 100.0).abs() < 0.5);
}

/// Escape restores the control and records nothing.
#[test]
fn cancelling_a_drag_restores_the_control() {
    let mut rig = Rig::new();
    rig.frame(press(150.0, 150.0));
    rig.frame(at(150.0, 150.0));
    rig.frame(press(200.0, 150.0));
    rig.frame(hold(260.0, 190.0));
    let cancel = OverlayInput {
        cancel: true,
        ..hold(260.0, 190.0)
    };
    rig.frame(cancel);
    assert!(!rig.canvas.dragging());
    assert!((rig.offsets()[0] - 100.0).abs() < 0.5);
    assert_eq!(
        rig.context
            .documents
            .current()
            .expect("document")
            .history()
            .undo_name(),
        "Place"
    );
}

/// Dragging from the ruler places a guide that is kept with the document.
#[test]
fn a_ruler_drag_places_a_guide() {
    let mut rig = Rig::new();
    rig.frame(at(700.0, 500.0));
    let frame = rig.frame(press(300.0, 8.0));
    assert!(frame.consumed);
    rig.frame(hold(300.0, 400.0));
    rig.frame(at(300.0, 400.0));
    let guides = &rig.context.project_state.guides;
    assert_eq!(guides.len(), 1);
    assert!(!guides[0].vertical);
    assert!((guides[0].position - 400.0).abs() < 0.5);
    assert_eq!(guides[0].document, "scratch/ui/test.ui");
    let frame = rig.frame(at(700.0, 500.0));
    assert!(frame.info.any_guide);
}

/// A guide dropped outside the interface is discarded.
#[test]
fn a_guide_dropped_outside_is_discarded() {
    let mut rig = Rig::new();
    rig.frame(at(700.0, 500.0));
    rig.frame(press(300.0, 8.0));
    rig.frame(hold(300.0, 900.0));
    rig.frame(at(300.0, 900.0));
    assert!(rig.context.project_state.guides.is_empty());
}

/// A preset is one undo entry and fills the parent.
#[test]
fn a_preset_is_one_undo_entry() {
    let mut rig = Rig::new();
    rig.frame(press(150.0, 150.0));
    let frame = rig.frame(at(150.0, 150.0));
    assert!(frame.info.editable);
    let full = preset_choices()
        .iter()
        .find(|choice| choice.key == "full_rect")
        .expect("preset");
    UiCanvas::apply_preset(&mut rig.context, &frame.info.selected, full);
    let document = rig.context.documents.current().expect("document");
    assert_eq!(document.history().undo_name(), "Layout Preset");
    let layout = layout_of(
        &document
            .content()
            .find_entity(rig.panel)
            .expect("entity")
            .components[0],
    );
    assert_eq!(layout.anchors, [0.0, 0.0, 1.0, 1.0]);
}

/// Without an interface the overlay stays out of the way.
#[test]
fn a_scene_without_controls_is_left_alone() {
    let mut context = EditorContext::with_asset_factory(typed_library);
    context.documents.create(DocumentKind::Scene);
    let mut session = PreviewSession::new();
    session.sync(&mut context);
    let mut canvas = UiCanvas::new();
    let frame = canvas.update(
        &mut context,
        &session.stage,
        &session.preview,
        &Theme::dark(Accent::Amber),
        area(),
        &press(10.0, 10.0),
    );
    assert!(!frame.consumed);
    assert!(!frame.info.active);
    assert!(frame.commands.is_empty());
}
