//! Embedding over Win32 with windows-sys.

#![allow(
    unsafe_code,
    reason = "every call here is a Win32 call that validates its handles"
)]

use std::ffi::c_void;

use crate::config::{EmbedError, WindowRect};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::Foundation::{FALSE, HWND, LPARAM, POINT, RECT, TRUE};
use windows_sys::Win32::Graphics::Gdi::{
    ClientToScreen, CombineRgn, CreateRectRgn, DeleteObject, RGN_DIFF, SetWindowRgn,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GetWindow, GetWindowRect, GetWindowThreadProcessId, HWND_BOTTOM,
    IsWindow, SW_HIDE, SW_SHOWNA, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos,
    ShowWindow,
};

use super::surface::Surface;

/// This program's window.
struct Win32Surface {
    /// The window whose client area foreign windows are placed over.
    parent: isize,
}

/// Search state for finding a process's top-level window.
struct Search {
    /// The process looked for.
    process_id: u32,
    /// The first matching window, zero until found.
    found: isize,
}

/// Wraps a native handle id as the system's handle type.
fn hwnd(handle: u64) -> HWND {
    handle as isize as HWND
}

/// Stops at the first window of the searched process that has no owner.
unsafe extern "system" fn match_process_window(window: HWND, parameter: LPARAM) -> i32 {
    // SAFETY: `parameter` is the address of the `Search` that `find` keeps alive
    // for the whole synchronous `EnumWindows` call.
    let search = unsafe { &mut *(parameter as *mut Search) };
    let mut owner = 0;
    // SAFETY: `window` comes from `EnumWindows` and `owner` is a valid out pointer.
    unsafe { GetWindowThreadProcessId(window, &mut owner) };
    // SAFETY: `window` comes from `EnumWindows`.
    let owned = !unsafe { GetWindow(window, GW_OWNER) }.is_null();
    if owner != search.process_id || owned {
        return TRUE;
    }
    search.found = window as isize;
    FALSE
}

/// Takes the Win32 handle of a winit window.
pub(super) fn connect(window: &winit::window::Window) -> Option<Box<dyn Surface + Send>> {
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(Box::new(Win32Surface {
            parent: handle.hwnd.get(),
        })),
        _ => None,
    }
}

impl Surface for Win32Surface {
    /// The first unowned top-level window of the process.
    fn find(&mut self, process_id: u64) -> Result<u64, EmbedError> {
        let mut search = Search {
            process_id: process_id as u32,
            found: 0,
        };
        // SAFETY: the callback only reads `search` through the pointer, which
        // outlives this synchronous call.
        unsafe {
            EnumWindows(
                Some(match_process_window),
                &mut search as *mut Search as LPARAM,
            )
        };
        if search.found == 0 {
            Err(EmbedError::NoWindow)
        } else {
            Ok(search.found as u64)
        }
    }

    /// Whether the handle still names a window.
    fn is_alive(&mut self, handle: u64) -> bool {
        // SAFETY: `IsWindow` accepts any handle value.
        unsafe { IsWindow(hwnd(handle)) != 0 }
    }

    /// Converts the rectangle's origin from this window's client area to the screen.
    fn placement(&mut self, rect: WindowRect, _scale: f32) -> WindowRect {
        let mut origin = POINT {
            x: rect.x,
            y: rect.y,
        };
        // SAFETY: `parent` is this program's live window and `origin` is a valid in-out pointer.
        unsafe { ClientToScreen(self.parent as HWND, &mut origin) };
        WindowRect {
            x: origin.x,
            y: origin.y,
            ..rect
        }
    }

    /// Moves the window to the bottom of the order without activating it.
    fn move_resize(&mut self, handle: u64, placement: WindowRect) -> Result<(), EmbedError> {
        // SAFETY: `SetWindowPos` validates the handle and fails for a dead window.
        unsafe {
            SetWindowPos(
                hwnd(handle),
                HWND_BOTTOM,
                placement.x,
                placement.y,
                placement.width,
                placement.height,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
            )
        };
        Ok(())
    }

    /// Sets a window region that is its bounds minus the cutouts.
    fn clip(
        &mut self,
        handle: u64,
        _placement: WindowRect,
        rect: WindowRect,
        cutouts: &[WindowRect],
        _scale: f32,
    ) -> Result<(), EmbedError> {
        let window = hwnd(handle);
        let mut bounds = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        // SAFETY: `bounds` is a valid out pointer and the call validates the handle.
        if unsafe { GetWindowRect(window, &mut bounds) } == 0 {
            return Err(EmbedError::Refused);
        }
        let mut client = POINT { x: 0, y: 0 };
        // SAFETY: `client` is a valid in-out pointer and the call validates the handle.
        unsafe { ClientToScreen(window, &mut client) };
        let inset_x = client.x - bounds.left;
        let inset_y = client.y - bounds.top;
        // SAFETY: creates a region this function owns until it is handed to the window.
        let region =
            unsafe { CreateRectRgn(0, 0, bounds.right - bounds.left, bounds.bottom - bounds.top) };
        for cutout in cutouts {
            let x = cutout.x - rect.x + inset_x;
            let y = cutout.y - rect.y + inset_y;
            // SAFETY: `region` is live; the hole is created, subtracted and deleted here.
            unsafe {
                let hole = CreateRectRgn(x, y, x + cutout.width, y + cutout.height);
                CombineRgn(region, region, hole, RGN_DIFF);
                DeleteObject(hole);
            }
        }
        // SAFETY: on success the window takes ownership of `region`.
        unsafe { SetWindowRgn(window, region, TRUE) };
        Ok(())
    }

    /// Removes the window region.
    fn clear_clip(&mut self, handle: u64) -> Result<(), EmbedError> {
        // SAFETY: a null region clears the clip; the call validates the handle.
        unsafe { SetWindowRgn(hwnd(handle), std::ptr::null_mut::<c_void>(), TRUE) };
        Ok(())
    }

    /// Shows the window without activating it.
    fn show(&mut self, handle: u64) -> Result<(), EmbedError> {
        // SAFETY: `ShowWindow` validates the handle.
        unsafe { ShowWindow(hwnd(handle), SW_SHOWNA) };
        Ok(())
    }

    /// Hides the window.
    fn hide(&mut self, handle: u64) -> Result<(), EmbedError> {
        // SAFETY: `ShowWindow` validates the handle.
        unsafe { ShowWindow(hwnd(handle), SW_HIDE) };
        Ok(())
    }

    /// Win32 applies requests immediately.
    fn flush(&mut self) -> Result<(), EmbedError> {
        Ok(())
    }
}
