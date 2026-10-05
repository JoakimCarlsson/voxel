//! What a windowing system provides for embedding foreign windows.

use crate::config::{EmbedError, WindowRect};

/// The operations the embedder needs from a windowing system. Handles are the
/// system's native window ids.
pub(super) trait Surface {
    /// Finds the top-level window of a process that is not owned by another.
    fn find(&mut self, process_id: u64) -> Result<u64, EmbedError>;

    /// Whether the window still exists.
    fn is_alive(&mut self, handle: u64) -> bool;

    /// Converts a rectangle in logical window pixels to the system's own
    /// coordinates, given how many physical pixels one logical pixel is.
    fn placement(&mut self, rect: WindowRect, scale: f32) -> WindowRect;

    /// Moves and resizes the window to a placement.
    fn move_resize(&mut self, handle: u64, placement: WindowRect) -> Result<(), EmbedError>;

    /// Clips the window to its placement minus the cutouts, which are given in
    /// logical pixels relative to the window's window-space `rect`.
    fn clip(
        &mut self,
        handle: u64,
        placement: WindowRect,
        rect: WindowRect,
        cutouts: &[WindowRect],
        scale: f32,
    ) -> Result<(), EmbedError>;

    /// Removes any clip.
    fn clear_clip(&mut self, handle: u64) -> Result<(), EmbedError>;

    /// Shows the window and gives it input focus where the system does that.
    fn show(&mut self, handle: u64) -> Result<(), EmbedError>;

    /// Hides the window and returns input focus to this program.
    fn hide(&mut self, handle: u64) -> Result<(), EmbedError>;

    /// Sends queued requests.
    fn flush(&mut self) -> Result<(), EmbedError>;
}
