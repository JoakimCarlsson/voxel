//! The placement algorithm shared by every windowing system.

use crate::config::{EmbedError, WindowRect};

use super::surface::Surface;

/// Windows smaller than this many pixels in either direction are hidden.
const MINIMUM_EXTENT: i32 = 8;

/// A foreign window parked over this one, with what has been applied to it.
struct Embedded {
    /// The process that owns the window.
    process_id: u64,
    /// The native window id.
    handle: u64,
    /// The placement last applied.
    applied: WindowRect,
    /// The cutouts last applied.
    cutouts: Vec<WindowRect>,
    /// Whether the window is shown.
    visible: bool,
    /// Whether a placement has been applied.
    placed: bool,
    /// Whether a clip is applied.
    clipped: bool,
}

/// Tracks the foreign windows parked over one window.
pub(crate) struct Embedder {
    /// The windowing system.
    surface: Box<dyn Surface + Send>,
    /// The windows found so far, in the order they were first placed.
    windows: Vec<Embedded>,
}

impl Embedder {
    /// Makes an embedder over a windowing system.
    pub(super) fn new(surface: Box<dyn Surface + Send>) -> Self {
        Self {
            surface,
            windows: Vec::new(),
        }
    }

    /// Finds the tracked window of a process, discovering it when it is new and
    /// dropping an entry whose window has gone.
    fn locate(&mut self, process_id: u64) -> Result<usize, EmbedError> {
        if let Some(index) = self
            .windows
            .iter()
            .position(|entry| entry.process_id == process_id)
        {
            if self.surface.is_alive(self.windows[index].handle) {
                return Ok(index);
            }
            self.windows.remove(index);
        }
        let handle = self.surface.find(process_id)?;
        self.windows.push(Embedded {
            process_id,
            handle,
            applied: WindowRect::default(),
            cutouts: Vec::new(),
            visible: false,
            placed: false,
            clipped: false,
        });
        Ok(self.windows.len() - 1)
    }

    /// Moves a process's window over `rect`, applies the cutouts, and shows or
    /// hides it, doing only what differs from the last call.
    pub(crate) fn place(
        &mut self,
        process_id: u64,
        rect: WindowRect,
        visible: bool,
        cutouts: &[WindowRect],
        scale: f32,
    ) -> Result<(), EmbedError> {
        let index = self.locate(process_id)?;
        let placement = self.surface.placement(rect, scale);
        let show =
            visible && placement.width >= MINIMUM_EXTENT && placement.height >= MINIMUM_EXTENT;
        let target = &mut self.windows[index];
        let handle = target.handle;
        if show && (!target.placed || target.applied != placement) {
            self.surface.move_resize(handle, placement)?;
            target.applied = placement;
            target.placed = true;
            target.cutouts.clear();
            if target.clipped {
                self.surface.clear_clip(handle)?;
                target.clipped = false;
            }
        }
        if show && target.cutouts != cutouts {
            if cutouts.is_empty() {
                if target.clipped {
                    self.surface.clear_clip(handle)?;
                    target.clipped = false;
                }
            } else {
                self.surface.clip(handle, placement, rect, cutouts, scale)?;
                target.clipped = true;
            }
            target.cutouts = cutouts.to_vec();
        }
        if target.visible != show {
            target.visible = show;
            if show {
                self.surface.show(handle)?;
            } else {
                self.surface.hide(handle)?;
            }
        }
        self.surface.flush()
    }

    /// Forgets a process's window.
    pub(crate) fn release(&mut self, process_id: u64) {
        self.windows.retain(|entry| entry.process_id != process_id);
    }
}
