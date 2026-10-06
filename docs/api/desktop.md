# Desktop

```rust
use voxel_engine::desktop;
```

The `voxel_engine::desktop` module exposes the desktop capabilities of the
platform layer, [`voxel_window`](window.md): file drop, cursor shapes, mouse
mode, clipboard, native file dialogs, window focus, display scale and the
per-user configuration directory, expressed in engine terms. No winit type
appears here, and none is needed to use it.

The functions that act on the window are only meaningful while
[`run`](engine.md) is driving one. The engine binds the window for the length of
a run on the main thread, so call them from the main thread, from `App` and
`Behavior` callbacks. Called before the window exists, after the run returns, or
in a headless run, they do nothing and return the empty value rather than
failing.

## `CursorShape`

| Value | Meaning |
| --- | --- |
| `Arrow` | The normal pointer. |
| `TextInput` | An I-beam over editable text. |
| `ResizeAll` | Move or pan in any direction. |
| `ResizeVertical` | Resize along the vertical axis. |
| `ResizeHorizontal` | Resize along the horizontal axis. |
| `ResizeDiagonalUp` | Resize along the bottom-left to top-right diagonal. |
| `ResizeDiagonalDown` | Resize along the top-left to bottom-right diagonal. |
| `Hand` | A clickable target. |
| `NotAllowed` | A drop that would be rejected. |

```rust
pub fn set_cursor_shape(shape: CursorShape);
```

Sets the cursor for the window until the next call.

## `MouseMode`

| Value | Meaning |
| --- | --- |
| `Visible` | Shown and free. Default. |
| `Captured` | Hidden and held in place, so movement arrives as relative motion. |
| `Confined` | Shown and kept inside the window. |

```rust
pub fn set_mouse_mode(mode: MouseMode);
pub fn mouse_mode() -> MouseMode;
```

The engine applies the requested mode at the start of the next frame. The user
interface owns the mouse only while the mode is `Visible`. The mode returns to
`Visible` when the run ends.

## `FileDrop`

| Field | Type | Meaning |
| --- | --- | --- |
| `path` | `PathBuf` | The dropped file. |
| `position` | `[f32; 2]` | Where it was dropped, in window pixels. |

The engine delivers one `FileDrop` per file through
[`App::file_dropped`](engine.md).

## File dialogs

```rust
pub struct FileFilter {
    pub name: String,
    pub extensions: Vec<String>,
}

pub struct FileDialog {
    pub title: String,
    pub directory: PathBuf,
    pub filters: Vec<FileFilter>,
    pub allow_many: bool,
}

pub fn show_open_file_dialog(dialog: &FileDialog, result: impl FnOnce(&[PathBuf]) + 'static);
pub fn show_save_file_dialog(dialog: &FileDialog, result: impl FnOnce(&[PathBuf]) + 'static);
pub fn show_open_folder_dialog(dialog: &FileDialog, result: impl FnOnce(&[PathBuf]) + 'static);
```

The dialogs are native and asynchronous: the call returns immediately and the
result is delivered later. The engine drains answered dialogs once per frame,
before the application's update, so the callback always runs on the main thread
between frames. A cancelled dialog delivers an empty slice. Dialogs still open
when the run ends are dropped without calling back.

`FileFilter::extensions` lists extensions without dots, for example `["prefab"]`
or `["vox", "prefab"]`; an empty list matches every file.
`FileFilter::from_pattern(name, pattern)` builds one from a semicolon-separated
list such as `"vox;prefab"`, where `*` matches everything. An empty `directory`
lets the system choose where to start.

## Clipboard

```rust
pub fn clipboard_text() -> String;
pub fn set_clipboard_text(text: &str) -> bool;
```

Reads and writes the system clipboard as UTF-8. `clipboard_text` returns an
empty string when the clipboard holds no text.

## Window

```rust
pub fn window_focused() -> bool;
pub fn raise_window();
pub fn request_quit();
pub fn set_window_title(title: &str);
pub fn window_handle() -> u64;
pub fn set_display_mode(mode: DisplayMode, size: DisplaySize) -> bool;
pub fn display_mode() -> DisplayMode;
pub fn window_size() -> DisplaySize;
pub fn desktop_size() -> DisplaySize;
pub fn display_scale() -> f32;
pub fn set_render_resolution(size: DisplaySize);
pub fn render_resolution() -> DisplaySize;
```

`DisplayMode` is `Windowed`, `Borderless` or `Fullscreen`. `DisplaySize` holds
`width` and `height` in physical pixels as `u32`.

`window_focused` reports whether the window has input focus, which is what an
application polls to notice that it has been away and should rescan the files
it depends on. It must not decide whether an embedded child window is shown: the
child takes focus from its parent, so tying visibility to focus oscillates every
frame. `window_handle` is this window's native handle, the X11 window id or the
Win32 handle, and zero where there is none; hand it to a child process through
[`WindowConfig::embed_parent`](window.md). `request_quit` asks the engine to
leave its frame loop as if the window had been closed: the current frame
finishes, then `run` returns success. `raise_window` brings the window to the
front, which is what an editor does when something asks it to show itself rather
than start a second copy.

`set_display_mode` changes the running window. `Windowed` is a bordered window of
the given size and `Borderless` the same without a border. `Fullscreen` covers
the display at its desktop resolution and never changes the video mode, so a
monitor never stretches the picture; its `size` argument is ignored. It returns
false when there is no window or the platform refused, which includes a
`Windowed` or `Borderless` request of size zero or a window manager that does
not give the requested size. `display_mode` is the last mode it applied.
`window_size` is the window's real size in pixels, which is what to check after
asking, because a window manager may not give the requested size. The renderer
follows the resize on its own, but a frame or two pass before the swapchain
matches, so an application that measures should wait. `desktop_size` is the
resolution of the display the window is on.

`set_render_resolution` makes the renderer draw at a size that is not the
window's. The picture is scaled into the window with its aspect ratio kept and
black bars where the shapes differ, so 2560 by 1440 in a 5120 by 1440 fullscreen
window is centred with a bar on each side, and the user interface still draws at
the window's own resolution on top. A zero in either dimension, the default,
renders at the window's size. The camera's aspect ratio and
`FrameInfo::aspect_ratio` follow the render resolution. `display_scale` is the
system scale factor of the display the window is on, and is 1 when there is no
window.

## Embedding another process

```rust
pub struct WindowRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

pub fn embedding_supported() -> bool;
pub fn place_embedded_window(
    process_id: u64,
    rect: WindowRect,
    visible: bool,
    cutouts: &[WindowRect],
) -> bool;
pub fn release_embedded_window(process_id: u64);
```

Positions another process's main window over a rectangle of this window's
client area, which is how a tool displays a program it launched inside one of
its own panels. The child process must have been started with
[`WindowConfig::embed_parent`](window.md) set to this process's
[`window_handle`](#window), which makes its window borderless and owned by this
one.

`rect` is in client coordinates of this window, the same space a user interface
lays out in. `process_id` comes from [`Process::id`](process.md). The window is
located by process id on first use and then remembered, so calling this every
frame is cheap: nothing is issued unless the rectangle or visibility actually
changed. Pass `visible` as false to hide the child without stopping it, and call
`release_embedded_window` when the process ends.

Returns false when the process has no window yet, which is normal for the first
frames after launching it, and when the platform has no implementation.
`embedding_supported` reports the latter up front; embedding is implemented on
Windows, and on Linux when the session runs through X11. Wayland has no protocol
for hosting another client's window, so a window that intends to host one asks
for the X11 backend through [`WindowConfig::embed_host`](window.md).

`cutouts` are rectangles, in the same client coordinates as `rect`, cut out of
the child window so what is behind them shows through. The child is a real
window on top of ours, so without this nothing the parent draws over it is
visible, and a menu or a dropdown opened above an embedded window would be
hidden by it. Pass the rectangles of whatever the parent needs to draw on top,
and an empty slice to clear them.

The child keeps its own window, process and swapchain: this moves that window,
it does not draw into ours. A child that stops responding therefore cannot block
the parent's interface.

## Configuration directory

```rust
pub fn preference_directory(organization: &str, application: &str) -> Option<PathBuf>;
pub fn executable_path() -> Option<PathBuf>;
```

`preference_directory` is the per-user directory an application may write its own
settings into, created if it does not exist, or `None` when the platform has
none. This is where settings belonging to the application itself go, never into
a project's source tree.

`executable_path` is the absolute path of the running program, which is what a
tool uses to launch a second copy of itself in another mode rather than
depending on some other binary being present. It returns `None` if the platform
cannot report it.

## Opening a path

| Function | Notes |
| --- | --- |
| `fn open_path(path: &Path) -> bool` | Opens a file or folder with whatever the desktop has registered for it. False when the path does not exist or the desktop refused. |
| `fn reveal_path(path: &Path) -> bool` | Shows the path in the desktop's file manager, selected where the platform supports it. |

These exist so a tool can hand a source file to the editor a person already
uses, rather than growing a text editor of its own. Nothing is assumed about
which application answers.

## Example

```rust
use voxel_engine::desktop::{self, FileDialog, FileFilter};

fn update(&mut self, _context: &mut AppContext<'_>, _frame: &FrameInfo) -> EngineResult {
    if std::mem::take(&mut self.open_requested) {
        let dialog = FileDialog {
            title: "Open Scene".to_owned(),
            filters: vec![FileFilter::from_pattern("Scene", "scene")],
            ..FileDialog::default()
        };
        let opened = Rc::clone(&self.opened);
        desktop::show_open_file_dialog(&dialog, move |paths| {
            opened.borrow_mut().extend_from_slice(paths);
        });
    }
    Ok(())
}

fn file_dropped(&mut self, drop: &FileDrop) {
    self.opened.borrow_mut().push(drop.path.clone());
}
```

See also: [Engine entry point](engine.md), [Process](process.md),
[Window](window.md).
