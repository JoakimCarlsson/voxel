//! Embedding over X11 with x11rb and the shape extension.

use crate::config::{EmbedError, WindowRect};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use x11rb::connection::Connection;
use x11rb::protocol::shape::{ConnectionExt as _, SK, SO};
use x11rb::protocol::xproto::{
    AtomEnum, ConfigureWindowAux, ConnectionExt as _, InputFocus, Rectangle, Window,
};
use x11rb::rust_connection::RustConnection;
use x11rb::{CURRENT_TIME, NONE};

use super::surface::Surface;

/// This program's window and a connection to its X server.
struct X11Surface {
    /// The connection embedding requests go through.
    connection: RustConnection,
    /// The window foreign windows are children of.
    parent: Window,
    /// The `_NET_WM_PID` atom.
    process_atom: u32,
}

/// Connects to the X server of a winit window, unless it is not an X11 window or
/// the server lacks the shape extension.
pub(super) fn connect(window: &winit::window::Window) -> Option<Box<dyn Surface + Send>> {
    let parent = match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Xlib(handle) => u32::try_from(handle.window).ok()?,
        RawWindowHandle::Xcb(handle) => handle.window.get(),
        _ => return None,
    };
    let (connection, _) = RustConnection::connect(None).ok()?;
    connection.shape_query_version().ok()?.reply().ok()?;
    let process_atom = connection
        .intern_atom(true, b"_NET_WM_PID")
        .ok()?
        .reply()
        .ok()?
        .atom;
    Some(Box::new(X11Surface {
        connection,
        parent,
        process_atom,
    }))
}

/// The window of a winit window when it is an X11 one.
fn window_id(window: &winit::window::Window) -> Option<u32> {
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Xlib(handle) => u32::try_from(handle.window).ok(),
        RawWindowHandle::Xcb(handle) => Some(handle.window.get()),
        _ => None,
    }
}

/// Gives an X11 window input focus.
pub(super) fn focus(window: &winit::window::Window) {
    let Some(id) = window_id(window) else {
        return;
    };
    let Ok((connection, _)) = RustConnection::connect(None) else {
        return;
    };
    let _ = connection.set_input_focus(InputFocus::PARENT, id, CURRENT_TIME);
    let _ = connection.flush();
}

/// Maps any request failure to a refusal.
fn refused<E>(_error: E) -> EmbedError {
    EmbedError::Refused
}

/// Multiplies every component of a rectangle by a factor, truncating.
fn scaled(rect: WindowRect, scale: f32) -> WindowRect {
    WindowRect {
        x: (rect.x as f32 * scale) as i32,
        y: (rect.y as f32 * scale) as i32,
        width: (rect.width as f32 * scale) as i32,
        height: (rect.height as f32 * scale) as i32,
    }
}

/// Converts a rectangle to the protocol's, clamping to its ranges.
fn protocol_rectangle(rect: WindowRect) -> Rectangle {
    Rectangle {
        x: rect.x.clamp(i16::MIN.into(), i16::MAX.into()) as i16,
        y: rect.y.clamp(i16::MIN.into(), i16::MAX.into()) as i16,
        width: rect.width.clamp(0, u16::MAX.into()) as u16,
        height: rect.height.clamp(0, u16::MAX.into()) as u16,
    }
}

impl X11Surface {
    /// Reads `_NET_WM_PID` of a window, zero when it has none.
    fn window_process(&self, window: Window) -> u64 {
        self.connection
            .get_property(false, window, self.process_atom, AtomEnum::CARDINAL, 0, 1)
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .and_then(|reply| reply.value32().and_then(|mut values| values.next()))
            .map_or(0, u64::from)
    }
}

impl Surface for X11Surface {
    /// The first child of this program's window that belongs to the process.
    fn find(&mut self, process_id: u64) -> Result<u64, EmbedError> {
        let children = self
            .connection
            .query_tree(self.parent)
            .map_err(refused)?
            .reply()
            .map_err(refused)?
            .children;
        children
            .into_iter()
            .find(|child| self.window_process(*child) == process_id)
            .map(u64::from)
            .ok_or(EmbedError::NoWindow)
    }

    /// Whether the server still answers for the window.
    fn is_alive(&mut self, handle: u64) -> bool {
        u32::try_from(handle).is_ok_and(|window| {
            self.connection
                .get_window_attributes(window)
                .ok()
                .is_some_and(|cookie| cookie.reply().is_ok())
        })
    }

    /// Scales the rectangle to physical pixels, which child windows are placed in.
    fn placement(&mut self, rect: WindowRect, scale: f32) -> WindowRect {
        scaled(rect, scale)
    }

    /// Configures the child's geometry.
    fn move_resize(&mut self, handle: u64, placement: WindowRect) -> Result<(), EmbedError> {
        let aux = ConfigureWindowAux::new()
            .x(placement.x)
            .y(placement.y)
            .width(placement.width.max(0) as u32)
            .height(placement.height.max(0) as u32);
        self.connection
            .configure_window(handle as Window, &aux)
            .map_err(refused)?;
        Ok(())
    }

    /// Sets the bounding shape to the placement, then subtracts the scaled cutouts.
    fn clip(
        &mut self,
        handle: u64,
        placement: WindowRect,
        rect: WindowRect,
        cutouts: &[WindowRect],
        scale: f32,
    ) -> Result<(), EmbedError> {
        let window = handle as Window;
        let full = protocol_rectangle(WindowRect {
            x: 0,
            y: 0,
            ..placement
        });
        let holes: Vec<Rectangle> = cutouts
            .iter()
            .map(|cutout| {
                protocol_rectangle(scaled(
                    WindowRect {
                        x: cutout.x - rect.x,
                        y: cutout.y - rect.y,
                        ..*cutout
                    },
                    scale,
                ))
            })
            .collect();
        self.connection
            .shape_rectangles(
                SO::SET,
                SK::BOUNDING,
                x11rb::protocol::xproto::ClipOrdering::UNSORTED,
                window,
                0,
                0,
                &[full],
            )
            .map_err(refused)?;
        self.connection
            .shape_rectangles(
                SO::SUBTRACT,
                SK::BOUNDING,
                x11rb::protocol::xproto::ClipOrdering::UNSORTED,
                window,
                0,
                0,
                &holes,
            )
            .map_err(refused)?;
        Ok(())
    }

    /// Resets the bounding shape to the whole window.
    fn clear_clip(&mut self, handle: u64) -> Result<(), EmbedError> {
        self.connection
            .shape_mask(SO::SET, SK::BOUNDING, handle as Window, 0, 0, NONE)
            .map_err(refused)?;
        Ok(())
    }

    /// Maps the window and focuses it.
    fn show(&mut self, handle: u64) -> Result<(), EmbedError> {
        let window = handle as Window;
        self.connection.map_window(window).map_err(refused)?;
        self.connection
            .set_input_focus(InputFocus::PARENT, window, CURRENT_TIME)
            .map_err(refused)?;
        Ok(())
    }

    /// Unmaps the window and focuses this program's window.
    fn hide(&mut self, handle: u64) -> Result<(), EmbedError> {
        self.connection
            .unmap_window(handle as Window)
            .map_err(refused)?;
        self.connection
            .set_input_focus(InputFocus::PARENT, self.parent, CURRENT_TIME)
            .map_err(refused)?;
        Ok(())
    }

    /// Flushes the connection.
    fn flush(&mut self) -> Result<(), EmbedError> {
        self.connection.flush().map_err(refused)
    }
}
