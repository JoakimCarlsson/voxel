//! Running the canvas overlay inside the editor frame: laying out the scene's
//! interface, taking the viewport pointer, and handing what is to be painted
//! to the viewport's interface.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use voxel_gui::{CursorShape, Modifiers, MouseButton, PaintContext, PhysicalKey, Rect, Theme};
use voxel_render::Renderer;
use voxel_ui::drawlist::ListPainter;

use super::overlay::CanvasFrame;
use super::preview::{AtlasTexture, UiPreview, atlas_texture, dirty_atlas, paint_interface};
use super::toolbar::{note_frame, with_canvas};
use crate::app::state::EditorState;
use crate::app::subsystem::OverlayInput;
use crate::viewport::CentreView;
use crate::viewport::recorder::{OverlayCommand, paint_commands};

/// What the driver keeps between frames.
struct Driver {
    /// Keeps the stage's interface laid out and recording.
    preview: UiPreview,
    /// The texture of the interface's glyph atlas.
    atlas: AtlasTexture,
    /// What the overlay recorded last frame.
    commands: Rc<Vec<OverlayCommand>>,
    /// The cursor the overlay asked for last frame.
    cursor: CursorShape,
}

thread_local! {
    /// The driver's state; the editor is single threaded.
    static DRIVER: RefCell<Driver> = RefCell::new(Driver {
        preview: UiPreview::new(),
        atlas: atlas_texture(),
        commands: Rc::new(Vec::new()),
        cursor: CursorShape::Arrow,
    });
}

/// The overlay input of this frame from the raw pointer state.
fn overlay_input(state: &EditorState, area: Rect, blocked: bool, typing: bool) -> OverlayInput {
    let input = &state.input;
    let pointer = input.pointer();
    let modifiers = input.modifiers();
    let inside = pointer.is_some_and(|at| area.contains(voxel_gui::Point::new(at[0], at[1])));
    OverlayInput {
        pointer: pointer.unwrap_or([0.0, 0.0]),
        hovered: inside && !blocked,
        pressed: inside && !blocked && input.was_pressed(MouseButton::Left),
        down: input.is_captured(MouseButton::Left),
        released: input.was_released(MouseButton::Left),
        cancel: !typing && input.key_pressed(PhysicalKey::Escape),
        control: modifiers.contains(Modifiers::CONTROL),
        shift: modifiers.contains(Modifiers::SHIFT),
        alt: modifiers.contains(Modifiers::ALT),
    }
}

/// Runs the interface preview and the overlay for this frame; true when the
/// overlay took the pointer, so the viewport must not act on it.
pub fn drive(state: &mut EditorState, pointer_blocked: bool, typing: bool) -> bool {
    let area = state.viewport.bounds_cell().get();
    let scene_shown = state.viewport.centre() == CentreView::Scene;
    let reference = (
        state.context.project.viewport_width,
        state.context.project.viewport_height,
    );
    let theme = state.theme.clone();
    let input = overlay_input(state, area, pointer_blocked, typing);
    let frame = DRIVER.with(|driver| {
        let mut driver = driver.borrow_mut();
        if !scene_shown {
            driver.commands = Rc::new(Vec::new());
            return CanvasFrame::default();
        }
        driver
            .preview
            .update(&mut state.session.stage, area, reference);
        let frame = with_canvas(|canvas| {
            canvas.update(
                &mut state.context,
                &state.session.stage,
                &state.session.preview,
                &theme,
                area,
                &input,
            )
        });
        driver.commands = Rc::new(frame.commands.clone());
        driver.cursor = frame.cursor;
        frame
    });
    note_frame(&frame);
    frame.consumed
}

/// The cursor the overlay asks for, the arrow when it asks for none.
pub fn cursor() -> CursorShape {
    DRIVER.with(|driver| driver.borrow().cursor)
}

/// What the viewport paints of the interface layer: a snapshot taken when the
/// view is built.
#[derive(Clone)]
pub struct InterfaceSnapshot {
    /// What the interface recorded.
    list: Option<Arc<ListPainter>>,
    /// The texture of its glyph atlas.
    texture: AtlasTexture,
    /// What the overlay recorded.
    commands: Rc<Vec<OverlayCommand>>,
}

/// Takes what the viewport paints over the world for the interface and the
/// overlay.
pub fn snapshot(state: &EditorState) -> InterfaceSnapshot {
    DRIVER.with(|driver| {
        let driver = driver.borrow();
        InterfaceSnapshot {
            list: state.session.stage.ui().draw_list(),
            texture: driver.atlas.clone(),
            commands: driver.commands.clone(),
        }
    })
}

/// Paints the interface and then the overlay over it.
pub fn paint<M>(
    cx: &mut PaintContext<'_, M>,
    bounds: Rect,
    snapshot: &InterfaceSnapshot,
    theme: &Theme,
) {
    if let Some(list) = &snapshot.list {
        paint_interface(cx, bounds, list, &snapshot.texture);
    }
    paint_commands(cx, &snapshot.commands, theme);
}

/// Uploads the interface's glyph atlas when it changed, so the layer can
/// sample it.
pub fn upload_atlas(state: &EditorState, renderer: &mut Renderer) {
    let Some((extent, pixels)) = dirty_atlas(&state.session.stage) else {
        return;
    };
    DRIVER.with(|driver| {
        let driver = driver.borrow();
        let old = driver.atlas.get();
        if old != 0 {
            renderer.destroy_ui_texture(old);
        }
        driver
            .atlas
            .set(renderer.create_ui_texture(extent, extent, &pixels));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::editor_state;
    use voxel_gui::{Point, Size};
    use voxel_window::{Event, EventKind};

    /// Escape cancels the overlay only while no text field has the keyboard.
    #[test]
    fn escape_is_ignored_while_typing() {
        let mut state = editor_state();
        state.input.observe_key(
            &Event {
                key: PhysicalKey::Escape,
                pressed: true,
                ..Event::of(EventKind::Key)
            },
            false,
        );
        let area = Rect::new(Point::ZERO, Size::new(100.0, 100.0));
        assert!(overlay_input(&state, area, false, false).cancel);
        assert!(!overlay_input(&state, area, false, true).cancel);
    }
}
