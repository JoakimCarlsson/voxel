//! The window calls: creating a window, pumping its events, and everything the
//! C++ engine asks of the desktop. A window is named by a nonzero integer, never
//! a pointer. The window itself is shared, so the renderer takes the same
//! window by token with [`window`]; the event loop is not, and stays on the
//! thread that created it, so every pump call has to come from that thread.
//!
//! Every pointer argument is to memory the caller owns, read or written during
//! the call and never kept. Variable-sized results come back through
//! caller-sized [`Buffer`]s: the call reports the full length and the caller
//! calls again with a larger buffer when it did not fit.

#![allow(
    unsafe_code,
    reason = "this module is where the caller's raw pointers become slices and references"
)]

use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::slice;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use voxel_window::{
    CursorMode, CursorShape, DialogKind, DisplayMode, DisplaySize, Event, EventPump, FileDialog,
    FileFilter, PendingDialog, Window, WindowDescriptor, WindowMode, WindowRect,
};

use super::buffer::Buffer;
use super::registry::Registry;
use super::window_types::{DialogC, EventC, MetricsC, RectC, SizeC, WindowConfigC};

/// The call succeeded.
const STATUS_OK: i32 = 0;

/// The buffer is too small; its `length` is the size needed.
const STATUS_BUFFER_TOO_SMALL: i32 = 4;

/// The window could not be created; the message buffer says why.
const STATUS_CREATE_FAILED: i32 = 2;

/// The platform refused the request.
const STATUS_REFUSED: i32 = 3;

/// The call panicked and did nothing.
const STATUS_PANIC: i32 = 0xFF00;

/// The token names no live window, or the call came from another thread than
/// the one that created the window.
const STATUS_NO_WINDOW: i32 = 0xFF01;

/// A required pointer argument was null.
const STATUS_NULL_ARGUMENT: i32 = 0xFF02;

/// The result of the event call when an event was written.
const EVENT_READY: i32 = 1;

/// The dialog is still open.
const DIALOG_PENDING: i32 = 0;

/// The dialog is closed and its paths were written.
const DIALOG_DONE: i32 = 1;

/// Every window.
static WINDOWS: Registry<Arc<Window>> = Registry::new();

/// Every file dialog that has not been answered.
static DIALOGS: Registry<Mutex<Dialog>> = Registry::new();

/// A dialog and, once it has closed, its packed answer, kept until the caller
/// has a buffer it fits in.
struct Dialog {
    /// The dialog.
    pending: PendingDialog,
    /// The packed paths, once the dialog has closed.
    answer: Option<Vec<u8>>,
}

thread_local! {
    /// The event loops of the windows this thread created.
    static PUMPS: RefCell<Vec<(u64, EventPump)>> = const { RefCell::new(Vec::new()) };
}

/// The window a token names, for the renderer to present to.
pub(super) fn window(token: u64) -> Option<Arc<Window>> {
    WINDOWS.get(token).map(|window| Arc::clone(&*window))
}

/// Runs `action` on the window a token names; `fallback` when there is none or
/// the action panics.
fn with_window<R>(token: u64, fallback: R, action: impl FnOnce(&Window) -> R) -> R {
    let Some(window) = window(token) else {
        return fallback;
    };
    catch_unwind(AssertUnwindSafe(|| action(&window))).unwrap_or(fallback)
}

/// Runs `action` on the event loop of a window; `fallback` when this thread has
/// none for the token or the action panics.
fn with_pump<R>(token: u64, fallback: R, action: impl FnOnce(&mut EventPump) -> R) -> R {
    let ran = PUMPS.with(|pumps| {
        let mut pumps = pumps.borrow_mut();
        let pump = pumps
            .iter_mut()
            .find(|(owner, _)| *owner == token)
            .map(|(_, pump)| pump)?;
        catch_unwind(AssertUnwindSafe(|| action(pump))).ok()
    });
    ran.unwrap_or(fallback)
}

/// The bytes a pointer and length name; empty for a zero length.
///
/// # Safety
///
/// A non-zero `length` needs `data` valid for reads of that many bytes.
unsafe fn bytes<'a>(data: *const u8, length: usize) -> &'a [u8] {
    if length == 0 || data.is_null() {
        return &[];
    }
    // SAFETY: guaranteed by the caller.
    unsafe { slice::from_raw_parts(data, length) }
}

/// The text a pointer and length name, with invalid UTF-8 replaced.
///
/// # Safety
///
/// As for [`bytes`].
unsafe fn text(data: *const u8, length: usize) -> String {
    // SAFETY: guaranteed by the caller.
    String::from_utf8_lossy(unsafe { bytes(data, length) }).into_owned()
}

/// The descriptor a creation request describes.
///
/// # Safety
///
/// `config.title` must satisfy [`bytes`] for `config.title_length`.
unsafe fn descriptor(config: &WindowConfigC) -> WindowDescriptor {
    WindowDescriptor {
        // SAFETY: guaranteed by the caller.
        title: unsafe { text(config.title, config.title_length) },
        width: u32::try_from(config.width).unwrap_or(0),
        height: u32::try_from(config.height).unwrap_or(0),
        mode: match config.mode {
            1 => WindowMode::Maximized,
            2 => WindowMode::Fullscreen,
            _ => WindowMode::Windowed,
        },
        resizable: config.flags & 1 != 0,
        borderless: config.flags & 2 != 0,
        always_on_top: config.flags & 4 != 0,
        embed_host: config.flags & 8 != 0,
        embed_parent: config.embed_handle,
    }
}

/// Creates a window and its event loop on the calling thread, which must be the
/// thread that will pump it. Writes the token to `token`.
///
/// Returns zero, or [`STATUS_CREATE_FAILED`] with the reason in `message`.
///
/// # Safety
///
/// `config`, `token` and `message` must be valid, `config.title` must be valid
/// for reads of its length, and `message.data` for writes of its capacity.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_window_create(
    config: *const WindowConfigC,
    token: *mut u64,
    message: *mut Buffer,
) -> i32 {
    // SAFETY: the caller guarantees the pointers are valid.
    let (Some(config), Some(token), Some(message)) = (
        unsafe { config.as_ref() },
        unsafe { token.as_mut() },
        unsafe { message.as_mut() },
    ) else {
        return STATUS_NULL_ARGUMENT;
    };
    // SAFETY: the caller guarantees the title is readable.
    let descriptor = unsafe { descriptor(config) };
    let created = catch_unwind(AssertUnwindSafe(|| EventPump::create(descriptor)));
    match created {
        Ok(Ok((pump, window))) => {
            let value = WINDOWS.insert(window);
            PUMPS.with(|pumps| pumps.borrow_mut().push((value, pump)));
            *token = value;
            STATUS_OK
        }
        Ok(Err(error)) => {
            // SAFETY: the caller guarantees `message` is writable for its capacity.
            unsafe { message.fill(error.to_string().as_bytes()) };
            STATUS_CREATE_FAILED
        }
        Err(_) => STATUS_PANIC,
    }
}

/// Destroys a window and its event loop. The window itself lives on while the
/// renderer holds it.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_window_destroy(token: u64) {
    let _ = catch_unwind(|| {
        PUMPS.with(|pumps| pumps.borrow_mut().retain(|(owner, _)| *owner != token));
        WINDOWS.remove(token);
    });
}

/// Runs the event loop for at most `timeout_ms` milliseconds, collecting
/// events; zero never blocks.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_window_pump(token: u64, timeout_ms: i32) -> i32 {
    let timeout = Duration::from_millis(u64::try_from(timeout_ms).unwrap_or(0));
    with_pump(token, STATUS_NO_WINDOW, |pump| {
        pump.pump(timeout);
        STATUS_OK
    })
}

/// Fills an event record and the payload buffer from an event.
///
/// # Safety
///
/// `payload` must satisfy the contract of [`Buffer::fill`].
unsafe fn write_event(event: &Event, out: &mut EventC, payload: &mut Buffer) {
    // SAFETY: guaranteed by the caller.
    unsafe { payload.fill(event.text.as_bytes()) };
    *out = EventC {
        kind: event.kind as u32,
        key: u32::from(event.key.id()),
        character: event.character,
        button: u32::from(event.button as u8),
        pressed: u32::from(event.pressed),
        repeat: u32::from(event.repeat),
        modifiers: event.modifiers.0,
        payload_length: u32::try_from(event.text.len()).unwrap_or(u32::MAX),
        x: event.x,
        y: event.y,
        dx: event.dx,
        dy: event.dy,
        width: event.width,
        height: event.height,
    };
}

/// Takes the oldest collected event into `out`, and its text or path into
/// `payload`.
///
/// Returns one when an event was taken, zero when there is none, and
/// [`STATUS_BUFFER_TOO_SMALL`] when the payload does not fit, in which case the
/// event stays queued and `payload.length` is the size needed.
///
/// # Safety
///
/// `out` and `payload` must be valid, and `payload.data` valid for writes of its
/// capacity.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_window_next_event(
    token: u64,
    out: *mut EventC,
    payload: *mut Buffer,
) -> i32 {
    // SAFETY: the caller guarantees the pointers are valid.
    let (Some(out), Some(payload)) = (unsafe { out.as_mut() }, unsafe { payload.as_mut() }) else {
        return STATUS_NULL_ARGUMENT;
    };
    with_pump(token, STATUS_NO_WINDOW, |pump| {
        let Some(needed) = pump.peek_payload_len() else {
            return 0;
        };
        if needed > payload.capacity {
            payload.length = needed;
            return STATUS_BUFFER_TOO_SMALL;
        }
        let Some(event) = pump.next_event() else {
            return 0;
        };
        // SAFETY: the caller guarantees `payload` is writable for its capacity.
        unsafe { write_event(&event, out, payload) };
        EVENT_READY
    })
}

/// Writes the sizes and state of a window to `out`.
///
/// # Safety
///
/// `out` must be valid for writes of one [`MetricsC`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_window_metrics(token: u64, out: *mut MetricsC) -> i32 {
    // SAFETY: the caller guarantees `out` is valid.
    let Some(out) = (unsafe { out.as_mut() }) else {
        return STATUS_NULL_ARGUMENT;
    };
    with_window(token, STATUS_NO_WINDOW, |window| {
        let (pixel_width, pixel_height) = window.pixel_size();
        let (width, height) = window.logical_size();
        *out = MetricsC {
            width: width.round() as i32,
            height: height.round() as i32,
            pixel_width: i32::try_from(pixel_width).unwrap_or(i32::MAX),
            pixel_height: i32::try_from(pixel_height).unwrap_or(i32::MAX),
            scale: window.scale_factor(),
            flags: u32::from(window.is_focused()) | (u32::from(window.is_minimized()) << 1),
        };
        STATUS_OK
    })
}

/// Applies a mouse mode: 0 visible, 1 captured, 2 confined. Returns one when the
/// grab was applied, zero when the platform refused it.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_window_set_mouse_mode(token: u64, mode: u32) -> i32 {
    let mode = match mode {
        1 => CursorMode::Captured,
        2 => CursorMode::Confined,
        _ => CursorMode::Visible,
    };
    with_window(token, 0, |window| i32::from(window.set_cursor_mode(mode)))
}

/// Starts or stops input method composition.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_window_set_text_input(token: u64, enabled: u32) {
    with_window(token, (), |window| window.set_text_input(enabled != 0));
}

/// Places the input method's candidate window, in logical pixels.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_window_set_text_input_area(
    token: u64,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
) {
    with_window(token, (), |window| {
        window.set_text_input_area(x, y, width, height);
    });
}

/// Sets the window title.
///
/// # Safety
///
/// `title` must be valid for reads of `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_window_set_title(token: u64, title: *const u8, length: usize) {
    // SAFETY: the caller guarantees the title is readable.
    let title = unsafe { text(title, length) };
    with_window(token, (), |window| window.set_title(&title));
}

/// Sets the cursor shape, numbered as the engine's `CursorShape`.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_window_set_cursor_shape(token: u64, shape: u32) {
    with_window(token, (), |window| {
        window.set_cursor_shape(CursorShape::from_id(shape));
    });
}

/// Raises the window above others and asks for focus.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_window_raise(token: u64) {
    with_window(token, (), Window::raise);
}

/// Queues a quit event, from any thread.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_window_request_quit(token: u64) {
    with_window(token, (), Window::request_quit);
}

/// The native window handle, or zero.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_window_native_handle(token: u64) -> u64 {
    with_window(token, 0, Window::native_handle)
}

/// Changes the display mode (0 windowed, 1 borderless, 2 fullscreen) and size.
/// Returns zero on success, [`STATUS_REFUSED`] when the size is empty or the
/// platform keeps refusing it.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_window_set_display_mode(
    token: u64,
    mode: u32,
    width: i32,
    height: i32,
) -> i32 {
    let mode = match mode {
        1 => DisplayMode::Borderless,
        2 => DisplayMode::Fullscreen,
        _ => DisplayMode::Windowed,
    };
    let size = DisplaySize {
        width: u32::try_from(width).unwrap_or(0),
        height: u32::try_from(height).unwrap_or(0),
    };
    with_window(token, STATUS_NO_WINDOW, |window| {
        if window.set_display_mode(mode, size).is_ok() {
            STATUS_OK
        } else {
            STATUS_REFUSED
        }
    })
}

/// Writes the size of the display the window is on to `out`.
///
/// # Safety
///
/// `out` must be valid for writes of one [`SizeC`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_window_desktop_size(token: u64, out: *mut SizeC) -> i32 {
    // SAFETY: the caller guarantees `out` is valid.
    let Some(out) = (unsafe { out.as_mut() }) else {
        return STATUS_NULL_ARGUMENT;
    };
    with_window(token, STATUS_NO_WINDOW, |window| {
        let size = window.desktop_size();
        *out = SizeC {
            width: i32::try_from(size.width).unwrap_or(i32::MAX),
            height: i32::try_from(size.height).unwrap_or(i32::MAX),
        };
        STATUS_OK
    })
}

/// Whether another process's window can be embedded in this one.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_window_embedding_supported(token: u64) -> u32 {
    with_window(token, 0, |window| u32::from(window.embedding_supported()))
}

/// The rectangle a record describes.
fn rect(record: &RectC) -> WindowRect {
    WindowRect {
        x: record.x,
        y: record.y,
        width: record.width,
        height: record.height,
    }
}

/// Parks the top-level window of a process over `rect`, showing or hiding it and
/// leaving `cutouts` uncovered. Returns zero on success.
///
/// # Safety
///
/// `rect` must be valid for reads of one [`RectC`], and `cutouts` for reads of
/// `cutout_count` of them, or `cutout_count` must be zero.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_window_place_embedded(
    token: u64,
    process_id: u64,
    target: *const RectC,
    visible: u32,
    cutouts: *const RectC,
    cutout_count: usize,
) -> i32 {
    // SAFETY: the caller guarantees `target` is valid.
    let Some(target) = (unsafe { target.as_ref() }) else {
        return STATUS_NULL_ARGUMENT;
    };
    let holes: Vec<WindowRect> = if cutout_count == 0 || cutouts.is_null() {
        Vec::new()
    } else {
        // SAFETY: the caller guarantees `cutouts` holds `cutout_count` records.
        unsafe { slice::from_raw_parts(cutouts, cutout_count) }
            .iter()
            .map(rect)
            .collect()
    };
    with_window(token, STATUS_NO_WINDOW, |window| {
        let placed = window.place_embedded_window(process_id, rect(target), visible != 0, &holes);
        if placed.is_ok() {
            STATUS_OK
        } else {
            STATUS_REFUSED
        }
    })
}

/// Forgets a process's embedded window.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_window_release_embedded(token: u64, process_id: u64) {
    with_window(token, (), |window| {
        window.release_embedded_window(process_id)
    });
}

/// Writes the clipboard text into `output`; empty when there is none.
///
/// # Safety
///
/// `output` must satisfy the contract of [`Buffer::fill`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_window_clipboard_get(output: *mut Buffer) -> i32 {
    // SAFETY: the caller guarantees `output` is valid.
    let Some(output) = (unsafe { output.as_mut() }) else {
        return STATUS_NULL_ARGUMENT;
    };
    let Ok(clipboard) = catch_unwind(voxel_window::clipboard_text) else {
        return STATUS_PANIC;
    };
    // SAFETY: the caller guarantees `output` is writable for its capacity.
    if unsafe { output.fill(clipboard.as_bytes()) } {
        STATUS_OK
    } else {
        STATUS_BUFFER_TOO_SMALL
    }
}

/// Replaces the clipboard text. Returns zero on success.
///
/// # Safety
///
/// `data` must be valid for reads of `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_window_clipboard_set(data: *const u8, length: usize) -> i32 {
    // SAFETY: the caller guarantees the text is readable.
    let text = unsafe { text(data, length) };
    match catch_unwind(|| voxel_window::set_clipboard_text(&text)) {
        Ok(true) => STATUS_OK,
        Ok(false) => STATUS_REFUSED,
        Err(_) => STATUS_PANIC,
    }
}

/// Writes a path into `output`, or reports that there is none.
///
/// # Safety
///
/// `output` must satisfy the contract of [`Buffer::fill`].
unsafe fn write_path(path: Option<PathBuf>, output: &mut Buffer) -> i32 {
    let Some(path) = path else {
        output.length = 0;
        return STATUS_REFUSED;
    };
    // SAFETY: guaranteed by the caller.
    if unsafe { output.fill(path.to_string_lossy().as_bytes()) } {
        STATUS_OK
    } else {
        STATUS_BUFFER_TOO_SMALL
    }
}

/// Creates and writes the per-user data directory of an application.
///
/// # Safety
///
/// The names must be valid for reads of their lengths and `output` must satisfy
/// the contract of [`Buffer::fill`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_window_preference_directory(
    organization: *const u8,
    organization_length: usize,
    application: *const u8,
    application_length: usize,
    output: *mut Buffer,
) -> i32 {
    // SAFETY: the caller guarantees the pointers are valid.
    let (organization, application, Some(output)) = (
        unsafe { text(organization, organization_length) },
        unsafe { text(application, application_length) },
        unsafe { output.as_mut() },
    ) else {
        return STATUS_NULL_ARGUMENT;
    };
    let Ok(path) = catch_unwind(|| voxel_window::preference_directory(&organization, &application))
    else {
        return STATUS_PANIC;
    };
    // SAFETY: the caller guarantees `output` is writable for its capacity.
    unsafe { write_path(path, output) }
}

/// Writes the path of the running executable.
///
/// # Safety
///
/// `output` must satisfy the contract of [`Buffer::fill`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_window_executable_path(output: *mut Buffer) -> i32 {
    // SAFETY: the caller guarantees `output` is valid.
    let Some(output) = (unsafe { output.as_mut() }) else {
        return STATUS_NULL_ARGUMENT;
    };
    let Ok(path) = catch_unwind(voxel_window::executable_path) else {
        return STATUS_PANIC;
    };
    // SAFETY: the caller guarantees `output` is writable for its capacity.
    unsafe { write_path(path, output) }
}

/// Opens a path with the system handler (`reveal` zero) or shows it in the file
/// manager (`reveal` one). Returns zero on success.
///
/// # Safety
///
/// `data` must be valid for reads of `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_window_open_path(
    data: *const u8,
    length: usize,
    reveal: u32,
) -> i32 {
    // SAFETY: the caller guarantees the path is readable.
    let path = PathBuf::from(unsafe { text(data, length) });
    let opened = catch_unwind(|| {
        if reveal != 0 {
            voxel_window::reveal_path(&path)
        } else {
            voxel_window::open_path(&path)
        }
    });
    match opened {
        Ok(true) => STATUS_OK,
        Ok(false) => STATUS_REFUSED,
        Err(_) => STATUS_PANIC,
    }
}

/// The filters a `name NUL pattern NUL` blob describes.
fn filters(blob: &[u8]) -> Vec<FileFilter> {
    let mut parts = blob.split(|byte| *byte == 0);
    let mut filters = Vec::new();
    while let (Some(name), Some(pattern)) = (parts.next(), parts.next()) {
        filters.push(FileFilter::from_pattern(
            &String::from_utf8_lossy(name),
            &String::from_utf8_lossy(pattern),
        ));
    }
    filters
}

/// Shows a file dialog parented to a window and writes the dialog's token to
/// `out`. The answer is taken with [`voxel_window_dialog_poll`].
///
/// # Safety
///
/// `request` and `out` must be valid, and the request's strings valid for reads
/// of their lengths.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_window_dialog_show(
    token: u64,
    request: *const DialogC,
    out: *mut u64,
) -> i32 {
    // SAFETY: the caller guarantees the pointers are valid.
    let (Some(request), Some(out)) = (unsafe { request.as_ref() }, unsafe { out.as_mut() }) else {
        return STATUS_NULL_ARGUMENT;
    };
    let Some(kind) = DialogKind::from_id(request.kind) else {
        return STATUS_REFUSED;
    };
    // SAFETY: the caller guarantees the strings are readable.
    let (title, directory, filter_blob) = unsafe {
        (
            text(request.title, request.title_length),
            text(request.directory, request.directory_length),
            bytes(request.filters, request.filters_length),
        )
    };
    let dialog = FileDialog {
        title,
        directory: PathBuf::from(directory),
        filters: filters(filter_blob),
        allow_many: request.allow_many != 0,
    };

    let parent = window(token);
    let shown = catch_unwind(AssertUnwindSafe(|| {
        voxel_window::show_dialog(kind, &dialog, parent.as_deref())
    }));
    match shown {
        Ok(pending) => {
            *out = DIALOGS.insert(Mutex::new(Dialog {
                pending,
                answer: None,
            }));
            STATUS_OK
        }
        Err(_) => STATUS_PANIC,
    }
}

/// Takes the answer of a dialog.
///
/// Returns zero while the dialog is open. Returns one once it is closed, with
/// the chosen paths written to `output` separated by NUL bytes and ended by one,
/// which is empty when the dialog was cancelled; the token is then dead. Returns
/// [`STATUS_BUFFER_TOO_SMALL`] when `output` is too small, with the answer kept
/// for the next call.
///
/// # Safety
///
/// `output` must satisfy the contract of [`Buffer::fill`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_window_dialog_poll(dialog: u64, output: *mut Buffer) -> i32 {
    // SAFETY: the caller guarantees `output` is valid.
    let Some(output) = (unsafe { output.as_mut() }) else {
        return STATUS_NULL_ARGUMENT;
    };
    let Some(pending) = DIALOGS.get(dialog) else {
        return STATUS_NO_WINDOW;
    };
    let mut entry = pending.lock().unwrap_or_else(PoisonError::into_inner);
    if entry.answer.is_none() {
        let Some(paths) = entry.pending.poll() else {
            return DIALOG_PENDING;
        };
        let mut packed = Vec::new();
        for path in &paths {
            packed.extend_from_slice(path.to_string_lossy().as_bytes());
            packed.push(0);
        }
        entry.answer = Some(packed);
    }
    let packed = entry.answer.as_deref().unwrap_or_default();
    // SAFETY: the caller guarantees `output` is writable for its capacity.
    if unsafe { output.fill(packed) } {
        drop(entry);
        DIALOGS.remove(dialog);
        DIALOG_DONE
    } else {
        STATUS_BUFFER_TOO_SMALL
    }
}
