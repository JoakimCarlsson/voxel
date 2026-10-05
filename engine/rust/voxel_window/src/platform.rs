//! What differs between windowing systems when the loop and the window are made.

#![allow(
    unsafe_code,
    reason = "a parent window handle and the Win32 owner calls are unsafe by their contracts"
)]

use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::{Window, WindowAttributes};

use crate::config::{WindowDescriptor, WindowError};

/// Whether the descriptor asks for the X11 backend: a program that embeds or is
/// embedded needs it, unless the user already chose a backend or there is no
/// X server to ask.
#[cfg(all(unix, not(target_vendor = "apple")))]
fn prefers_x11(descriptor: &WindowDescriptor) -> bool {
    (descriptor.embed_host || descriptor.embed_parent != 0)
        && std::env::var_os("WINIT_UNIX_BACKEND").is_none()
        && std::env::var_os("DISPLAY").is_some()
}

/// Builds the event loop, on the X11 backend where embedding asks for it.
///
/// # Errors
///
/// Returns [`WindowError::EventLoop`] when winit cannot create it.
#[cfg(all(unix, not(target_vendor = "apple")))]
pub(crate) fn build_event_loop(
    descriptor: &WindowDescriptor,
) -> Result<EventLoop<()>, WindowError> {
    use winit::platform::x11::EventLoopBuilderExtX11;
    let mut builder = EventLoop::builder();
    if prefers_x11(descriptor) {
        builder.with_x11();
    }
    builder.build().map_err(WindowError::EventLoop)
}

/// Builds the event loop.
///
/// # Errors
///
/// Returns [`WindowError::EventLoop`] when winit cannot create it.
#[cfg(not(all(unix, not(target_vendor = "apple"))))]
pub(crate) fn build_event_loop(
    _descriptor: &WindowDescriptor,
) -> Result<EventLoop<()>, WindowError> {
    EventLoop::builder().build().map_err(WindowError::EventLoop)
}

/// Whether the running loop is on the X11 backend.
#[cfg(all(unix, not(target_vendor = "apple")))]
pub(crate) fn is_x11(event_loop: &ActiveEventLoop) -> bool {
    use winit::platform::x11::ActiveEventLoopExtX11;
    event_loop.is_x11()
}

/// Whether the running loop is on the X11 backend.
#[cfg(not(all(unix, not(target_vendor = "apple"))))]
pub(crate) fn is_x11(_event_loop: &ActiveEventLoop) -> bool {
    false
}

/// Makes the window a child of a foreign X11 window, when there is one and the
/// loop is on X11.
pub(crate) fn with_embed_parent(
    attributes: WindowAttributes,
    parent: u64,
    x11: bool,
) -> WindowAttributes {
    if parent == 0 || !x11 {
        return attributes;
    }
    #[cfg(unix)]
    {
        let handle = raw_window_handle::XlibWindowHandle::new(parent as std::ffi::c_ulong);
        // SAFETY: the host that passed the handle owns the parent window and
        // keeps it alive for as long as this embedded window runs.
        unsafe {
            attributes.with_parent_window(Some(raw_window_handle::RawWindowHandle::Xlib(handle)))
        }
    }
    #[cfg(not(unix))]
    {
        attributes
    }
}

/// Gives a Win32 window the foreign window as its owner, hides it from the
/// task bar, and shows it without activating it.
#[cfg(all(windows, target_pointer_width = "64"))]
pub(crate) fn adopt_owner(window: &Window, owner: u64) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GWLP_HWNDPARENT, GetWindowLongPtrW, SW_HIDE, SW_SHOWNA, SetWindowLongPtrW,
        ShowWindow, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
    };
    if owner == 0 {
        return;
    }
    let Ok(handle) = window.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return;
    };
    let hwnd = handle.hwnd.get() as windows_sys::Win32::Foundation::HWND;
    // SAFETY: `hwnd` is the live window winit just created, and the style calls
    // validate the handle and the owner they are given.
    unsafe {
        ShowWindow(hwnd, SW_HIDE);
        let mut extended = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        extended &= !(WS_EX_APPWINDOW as isize);
        extended |= WS_EX_TOOLWINDOW as isize;
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, extended);
        SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, owner as isize);
        ShowWindow(hwnd, SW_SHOWNA);
    }
}

/// Nothing to do: only Windows owns its embedded window this way.
#[cfg(not(all(windows, target_pointer_width = "64")))]
pub(crate) fn adopt_owner(_window: &Window, _owner: u64) {}
