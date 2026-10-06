//! The regions painting registers and the popups it opens.

use std::rc::Rc;

use crate::behavior::Behavior;
use crate::geometry::Rect;

/// A rectangle of the window that does something with input.
pub(crate) struct Region<M> {
    /// The part of the region in sight: its bounds cut to the clip in force.
    pub bounds: Rect,
    /// The bounds as painted, before clipping.
    pub full: Rect,
    /// The layer it was painted in; later layers are over earlier ones.
    pub layer: u32,
    /// The region it was painted inside, if any.
    pub parent: Option<usize>,
    /// What it does.
    pub behavior: Behavior<M>,
}

/// A popup painted this frame.
pub(crate) struct PopupInfo<M> {
    /// The layer it was painted in.
    pub layer: u32,
    /// Where it is on the window.
    pub rect: Rect,
    /// What dismissing it sends, when it can be dismissed.
    pub on_dismiss: Option<Rc<dyn Fn() -> Option<M>>>,
    /// Whether it blocks the pointer from everything under it.
    pub modal: bool,
    /// An area a press does not dismiss it from, such as the control that
    /// opened it.
    pub ignore: Option<Rect>,
}

/// What painting registers in one frame.
pub(crate) struct FrameSink<M> {
    /// The regions in paint order.
    pub regions: Vec<Region<M>>,
    /// The regions being painted inside of, innermost last.
    pub stack: Vec<usize>,
    /// The popups.
    pub popups: Vec<PopupInfo<M>>,
    /// The areas drawn over the window that the game view must not cover.
    pub overlays: Vec<Rect>,
    /// The earliest time the interface wants a frame without any event.
    pub wake: Option<std::time::Duration>,
}

impl<M> Default for FrameSink<M> {
    /// An empty sink.
    fn default() -> Self {
        Self {
            regions: Vec::new(),
            stack: Vec::new(),
            popups: Vec::new(),
            overlays: Vec::new(),
            wake: None,
        }
    }
}
