//! The scene's interface as the stage realizes it: kept non-interactive, laid
//! out over the letterboxed viewport, and painted into the toolkit's draw list
//! under the canvas overlay.

use std::cell::Cell;
use std::rc::Rc;

use voxel_gui::{Foreign, PaintContext, Point, Rect, interface_font};
use voxel_stage::Stage;
use voxel_ui::drawlist::ListPainter;
use voxel_ui::geometry::Vec2;

use super::layout::letterboxed_rect;

/// Whether the stage's interface records drawing, kept per stage by the
/// preview so the font is loaded once.
#[derive(Debug, Default)]
pub struct UiPreview {
    /// Whether drawing was enabled on the stage's interface.
    drawing: bool,
}

impl UiPreview {
    /// A preview that has not enabled drawing yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the interface rectangle from the viewport area and the project's
    /// reference resolution, resolves the control hierarchy, lays the controls
    /// out and records what they draw. Does nothing for an empty area.
    pub fn update(&mut self, stage: &mut Stage, area: Rect, reference: (i32, i32)) {
        stage.ui_mut().set_interactive(false);
        if area.width() <= 0.0 || area.height() <= 0.0 || reference.0 <= 0 || reference.1 <= 0 {
            return;
        }
        if !self.drawing {
            stage
                .ui_mut()
                .enable_drawing(Some(interface_font().to_vec()));
            self.drawing = true;
        }
        let rect = letterboxed_rect(
            Vec2::new(area.left(), area.top()),
            Vec2::new(area.width(), area.height()),
            Vec2::new(reference.0 as f32, reference.1 as f32),
        );
        stage.ui_mut().set_viewport_rect(rect);
        stage.resolve_ui_hierarchy();
        stage.ui_mut().draw();
    }

    /// Forgets that drawing was enabled, for a stage that was replaced.
    pub fn reset(&mut self) {
        self.drawing = false;
    }
}

/// The texture the interface's glyph atlas is uploaded as, written by the host
/// and read when the interface is painted; zero until it exists.
pub type AtlasTexture = Rc<Cell<u64>>;

/// A cell for the id of the atlas texture.
pub fn atlas_texture() -> AtlasTexture {
    Rc::new(Cell::new(0))
}

/// Takes the atlas pixels when they changed since the last call: the side of
/// the square atlas and its RGBA pixels, for the host to upload.
pub fn dirty_atlas(stage: &Stage) -> Option<(u32, Vec<u8>)> {
    let list = stage.ui().draw_list()?;
    list.with_dirty_atlas(|extent, pixels| (extent, pixels.to_vec()))
}

/// Paints the recorded interface of a stage into `bounds`; nothing before the
/// atlas texture exists.
pub fn paint_interface<M>(
    cx: &mut PaintContext<'_, M>,
    bounds: Rect,
    list: &ListPainter,
    texture: &AtlasTexture,
) {
    let atlas = texture.get();
    if atlas == 0 {
        return;
    }
    cx.with_clip(bounds, |cx| {
        list.with_data(|vertices, indices, commands| {
            cx.foreign(&Foreign {
                vertices,
                indices,
                commands,
                texture: atlas,
                origin: Point::ZERO,
                zoom: 1.0,
            });
        });
    });
}
