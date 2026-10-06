//! Embedding another process's window in this one, over X11 or Win32.
//!
//! `placement` holds the platform-independent bookkeeping, `surface` the
//! operations a windowing system provides, and `x11` and `win32` implement them.

mod placement;
mod surface;
#[cfg(windows)]
mod win32;
#[cfg(unix)]
mod x11;

pub(crate) use placement::Embedder;

/// Connects an embedder to the windowing system of `window`, when that system
/// can embed foreign windows.
pub(crate) fn connect(window: &winit::window::Window) -> Option<Embedder> {
    #[cfg(unix)]
    let surface = x11::connect(window);
    #[cfg(windows)]
    let surface = win32::connect(window);
    #[cfg(not(any(unix, windows)))]
    let surface = {
        let _ = window;
        None::<Box<dyn surface::Surface + Send>>
    };
    surface.map(Embedder::new)
}

/// Gives an embedded child window keyboard focus, where the windowing system
/// leaves that to the program.
pub(crate) fn focus(window: &winit::window::Window) {
    #[cfg(unix)]
    x11::focus(window);
    #[cfg(not(unix))]
    let _ = window;
}
