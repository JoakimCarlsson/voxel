//! The ui subsystem of the editor: layout math, guides and the headless logic of
//! the canvas that edits UI controls in the viewport.

pub mod canvas;
pub mod drive;
pub mod guides;
pub mod layout;
pub mod overlay;
pub mod preview;
pub mod toolbar;

pub use canvas::{
    ControlDrag, ControlTree, DragEnd, Geometry, GuideDrag, Handle, HandleCursor, Hit, Selected,
    SnapCandidates, anchor_point, apply_preset, container_owned, hit_test, pick_handle,
    snap_settings, ui_component,
};
pub use guides::{GuideLine, decode_guide, decode_guides, encode_guide, encode_guides};
pub use layout::{
    CUSTOM_PRESET, ControlLayout, LayoutPreset, OffsetDrag, PointerTarget, PresetChoice,
    SIDE_BOTTOM, SIDE_COUNT, SIDE_LEFT, SIDE_RIGHT, SIDE_TOP, SnapResult, SnapSettings,
    anchor_dragged, begins_drag, gather_edges, layout_of, letterboxed_rect, offset_dragged,
    preset_choices, preset_layout, rect_of, snap_axis, write_layout,
};

/// Registers the interface subsystem: the toolbar's message handler. The
/// canvas itself is driven by the viewport through [`toolbar::with_canvas`].
pub fn register(registry: &mut crate::app::subsystem::SubsystemRegistry) {
    toolbar::register(registry);
}

#[cfg(test)]
mod overlay_tests;
#[cfg(test)]
mod tests;
