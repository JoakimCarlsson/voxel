//! The viewport driven by scripted pointer and keyboard input: navigation,
//! picking and the transform gizmo, with no window and no device.

use voxel_authoring::document::{Command, DocumentKind, make_entity};
use voxel_document::Guid;
use voxel_gui::{Rect, Theme};
use voxel_math::Vec3;
use voxel_window::{Event, EventKind, MouseButton, PhysicalKey};

use super::centre::{FrameFacts, SceneAccess, Viewport};
use super::gizmo_draw::{GizmoDraw, GizmoView};
use super::input::RawInput;
use super::transform_gizmo::GizmoMode;
use crate::app::assets::typed_library;
use crate::app::context::EditorContext;
use crate::preview::session::PreviewSession;

/// The size of the area the viewport is drawn in.
const AREA: Rect = Rect::from_xywh(100.0, 50.0, 800.0, 600.0);

/// A viewport over a stage holding one entity at the origin.
struct Rig {
    /// The document and the project around it.
    context: EditorContext,
    /// The stage.
    session: PreviewSession,
    /// The viewport under test.
    viewport: Viewport,
    /// The scripted input.
    input: RawInput,
    /// The theme.
    theme: Theme,
    /// The entity at the origin.
    node: Guid,
    /// The seconds each frame lasts.
    delta: f32,
}

impl Rig {
    /// Builds the rig and runs one frame so the camera is placed.
    fn new() -> Self {
        let mut context = EditorContext::with_asset_factory(typed_library);
        context.documents.create(DocumentKind::Scene);
        let node = {
            let document = context.documents.current_mut().expect("document");
            let entity = make_entity("A");
            let id = entity.id;
            let mut next = document.state().clone();
            next.content.entities.push(entity);
            document.apply(Command::replace_state(next, "Add", id));
            id
        };
        let mut session = PreviewSession::new();
        session.sync(&mut context);
        let mut viewport = Viewport::new();
        viewport.attach(&mut session.stage).expect("camera");
        viewport.bounds_cell().set(AREA);
        let mut rig = Self {
            context,
            session,
            viewport,
            input: RawInput::default(),
            theme: Theme::default(),
            node,
            delta: 1.0 / 60.0,
        };
        rig.frame();
        rig
    }

    /// Runs one frame of the viewport and clears the input edges.
    fn frame(&mut self) {
        let facts = FrameFacts {
            input: &self.input,
            delta_seconds: self.delta,
            text_input: false,
            pointer_blocked: false,
            theme: &self.theme,
        };
        let context = &mut self.context;
        let scene = SceneAccess {
            stage: &mut self.session.stage,
            document: context.documents.current_mut(),
            registry: &context.registry,
            assets: context.assets.library_mut(),
            settings: &context.settings,
        };
        self.viewport.update(&facts, scene, &[]);
        self.session.sync(&mut self.context);
        self.input.end_frame();
    }

    /// Moves the pointer.
    fn move_to(&mut self, at: [f32; 2]) {
        let from = self.input.pointer().unwrap_or(at);
        self.input.observe_pointer(
            &Event {
                x: at[0],
                y: at[1],
                dx: at[0] - from[0],
                dy: at[1] - from[1],
                ..Event::of(EventKind::PointerMoved)
            },
            false,
        );
    }

    /// Presses or releases a button where the pointer is.
    fn button(&mut self, button: MouseButton, pressed: bool) {
        let at = self.input.pointer().unwrap_or([0.0, 0.0]);
        self.input.observe_pointer(
            &Event {
                button,
                pressed,
                x: at[0],
                y: at[1],
                ..Event::of(EventKind::MouseButton)
            },
            pressed,
        );
    }

    /// Projects a world point through the viewport's camera.
    fn screen(&mut self, world: Vec3) -> [f32; 2] {
        let camera = self.session.stage.current_camera().expect("camera");
        let source = self.session.stage.camera(camera).expect("camera").source();
        GizmoDraw::new(
            source,
            GizmoView {
                min: [AREA.left(), AREA.top()],
                size: [AREA.width(), AREA.height()],
                aspect: AREA.width() / AREA.height(),
            },
        )
        .project(world)
        .expect("in front of the camera")
    }

    /// The pixels one meter spans at a world point.
    fn pixels_per_meter(&mut self, world: Vec3) -> f32 {
        let here = self.screen(world);
        let there = self.screen(world + self.viewport.control().transform().basis.x);
        (there[0] - here[0]).hypot(there[1] - here[1])
    }

    /// The document's node.
    fn origin_of_node(&self) -> Vec3 {
        let document = self.context.documents.current().expect("document");
        document
            .content()
            .find_entity(self.node)
            .expect("entity")
            .transform
            .origin
    }
}

/// A click on a node with the select tool selects it, and a click on nothing
/// clears the selection.
#[test]
fn clicking_picks_the_node_under_the_pointer() {
    let mut rig = Rig::new();
    rig.viewport.set_mode(GizmoMode::Select);
    let target = rig.screen(Vec3::ZERO);
    rig.move_to(target);
    rig.button(MouseButton::Left, true);
    rig.frame();
    rig.button(MouseButton::Left, false);
    rig.frame();
    let document = rig.context.documents.current().expect("document");
    assert_eq!(document.selection().primary(), rig.node);

    rig.move_to([AREA.left() + 5.0, AREA.top() + 5.0]);
    rig.button(MouseButton::Left, true);
    rig.frame();
    rig.button(MouseButton::Left, false);
    rig.frame();
    let document = rig.context.documents.current().expect("document");
    assert!(document.selection().is_empty());
}

/// A press that moves far is a drag, not a click.
#[test]
fn dragging_does_not_pick() {
    let mut rig = Rig::new();
    rig.viewport.set_mode(GizmoMode::Select);
    let target = rig.screen(Vec3::ZERO);
    rig.move_to(target);
    rig.button(MouseButton::Left, true);
    rig.frame();
    rig.move_to([target[0] + 40.0, target[1]]);
    rig.frame();
    rig.move_to(target);
    rig.button(MouseButton::Left, false);
    rig.frame();
    let document = rig.context.documents.current().expect("document");
    assert!(document.selection().is_empty());
}

/// Dragging the x handle of the move gizmo previews the node live and commits
/// one undo entry on release.
#[test]
fn dragging_the_gizmo_moves_the_node_with_one_undo_entry() {
    let mut rig = Rig::new();
    rig.context
        .documents
        .current_mut()
        .expect("document")
        .selection_mut()
        .set(rig.node);
    rig.viewport.set_mode(GizmoMode::Move);
    rig.frame();
    let depth = rig
        .context
        .documents
        .current()
        .expect("document")
        .history()
        .depth();

    let per_meter = rig.pixels_per_meter(Vec3::ZERO);
    let grab = rig.screen(Vec3::new(45.0 / per_meter, 0.0, 0.0));
    rig.move_to(grab);
    rig.frame();
    rig.button(MouseButton::Left, true);
    rig.frame();
    let drag = rig.screen(Vec3::new(85.0 / per_meter, 0.0, 0.0));
    rig.move_to(drag);
    rig.frame();
    assert!(rig.viewport.dragging_gizmo());
    assert!(rig.origin_of_node().x > 0.1);
    assert_eq!(
        rig.context
            .documents
            .current()
            .expect("document")
            .history()
            .depth(),
        depth
    );

    rig.button(MouseButton::Left, false);
    rig.frame();
    assert!(!rig.viewport.dragging_gizmo());
    let document = rig.context.documents.current_mut().expect("document");
    assert_eq!(document.history().depth(), depth + 1);
    let moved = rig.origin_of_node();
    assert!(moved.x > 0.1 && moved.y.abs() < 1e-3 && moved.z.abs() < 1e-3);
    rig.context
        .documents
        .current_mut()
        .expect("document")
        .undo();
    assert!(rig.origin_of_node().x.abs() < 1e-6);
}

/// Escape during a drag restores the node and records nothing.
#[test]
fn escape_cancels_a_gizmo_drag() {
    let mut rig = Rig::new();
    rig.context
        .documents
        .current_mut()
        .expect("document")
        .selection_mut()
        .set(rig.node);
    rig.viewport.set_mode(GizmoMode::Move);
    rig.frame();
    let depth = rig
        .context
        .documents
        .current()
        .expect("document")
        .history()
        .depth();
    let per_meter = rig.pixels_per_meter(Vec3::ZERO);
    let grab = rig.screen(Vec3::new(45.0 / per_meter, 0.0, 0.0));
    rig.move_to(grab);
    rig.frame();
    rig.button(MouseButton::Left, true);
    rig.frame();
    let drag = rig.screen(Vec3::new(85.0 / per_meter, 0.0, 0.0));
    rig.move_to(drag);
    rig.frame();
    rig.input.observe_key(
        &Event {
            key: PhysicalKey::Escape,
            pressed: true,
            ..Event::of(EventKind::Key)
        },
        false,
    );
    rig.frame();
    rig.button(MouseButton::Left, false);
    rig.frame();
    assert!(rig.origin_of_node().x.abs() < 1e-3);
    assert_eq!(
        rig.context
            .documents
            .current()
            .expect("document")
            .history()
            .depth(),
        depth
    );
}

/// Holding the right button and a movement key flies the camera.
#[test]
fn right_button_flies_with_the_keys() {
    let mut rig = Rig::new();
    rig.delta = 0.5;
    let before = rig.viewport.control().target();
    rig.move_to([400.0, 300.0]);
    rig.button(MouseButton::Right, true);
    rig.input.observe_key(
        &Event {
            key: PhysicalKey::W,
            pressed: true,
            ..Event::of(EventKind::Key)
        },
        false,
    );
    rig.frame();
    assert!(rig.viewport.navigating());
    let after = rig.viewport.control().target();
    assert!((after - before).length() > 0.5);
    rig.button(MouseButton::Right, false);
    rig.frame();
    assert!(!rig.viewport.navigating());
}

/// Dragging with the middle button orbits and the wheel zooms.
#[test]
fn middle_button_orbits_and_the_wheel_zooms() {
    let mut rig = Rig::new();
    let yaw_before = rig.viewport.control().position();
    rig.move_to([400.0, 300.0]);
    rig.button(MouseButton::Middle, true);
    rig.frame();
    rig.move_to([460.0, 300.0]);
    rig.frame();
    let yaw_after = rig.viewport.control().position();
    assert!((yaw_after - yaw_before).length() > 0.1);
    rig.button(MouseButton::Middle, false);
    rig.frame();

    let distance = rig.viewport.control().distance();
    rig.input.observe_pointer(
        &Event {
            dy: 3.0,
            ..Event::of(EventKind::MouseWheel)
        },
        false,
    );
    rig.frame();
    assert!(rig.viewport.control().distance() < distance);
}

/// A press outside the viewport that the toolkit took does not navigate.
#[test]
fn unclaimed_presses_do_nothing() {
    let mut rig = Rig::new();
    let before = rig.viewport.control().position();
    rig.move_to([400.0, 300.0]);
    rig.input.observe_pointer(
        &Event {
            button: MouseButton::Middle,
            pressed: true,
            x: 400.0,
            y: 300.0,
            ..Event::of(EventKind::MouseButton)
        },
        false,
    );
    rig.move_to([480.0, 300.0]);
    rig.frame();
    assert_eq!(rig.viewport.control().position(), before);
}

/// The overlay records the axis indicator and the box of the selection.
#[test]
fn overlay_holds_the_axis_indicator_and_selection_box() {
    let mut rig = Rig::new();
    let empty = rig.viewport.overlay().len();
    assert!(empty > 0);
    rig.context
        .documents
        .current_mut()
        .expect("document")
        .selection_mut()
        .set(rig.node);
    rig.frame();
    assert!(rig.viewport.overlay().len() > empty);
}

/// A zero-sized area records nothing and does not fail.
#[test]
fn a_collapsed_area_is_survived() {
    let mut rig = Rig::new();
    rig.viewport.bounds_cell().set(Rect::ZERO);
    rig.frame();
    assert!(rig.viewport.overlay().is_empty());
}

/// Switching to the Game view fits the surface and cuts popups out of it.
#[test]
fn the_game_view_fits_a_surface_and_cuts_out_popups() {
    let mut rig = Rig::new();
    rig.viewport.set_centre(super::CentreView::Game);
    let popup = Rect::from_xywh(150.0, 100.0, 60.0, 40.0);
    let facts = FrameFacts {
        input: &rig.input,
        delta_seconds: 0.016,
        text_input: false,
        pointer_blocked: false,
        theme: &rig.theme,
    };
    let context = &mut rig.context;
    let scene = SceneAccess {
        stage: &mut rig.session.stage,
        document: context.documents.current_mut(),
        registry: &context.registry,
        assets: context.assets.library_mut(),
        settings: &context.settings,
    };
    rig.viewport.update(
        &facts,
        scene,
        &[popup, Rect::from_xywh(5000.0, 0.0, 10.0, 10.0)],
    );
    let surface = rig.viewport.game_surface();
    assert!(surface.visible);
    assert!((surface.size[0] - AREA.width()).abs() <= 1.0);
    assert_eq!(rig.viewport.game_cutouts().len(), 1);
    assert_eq!(rig.viewport.game_cutouts()[0].width, 60);
}
