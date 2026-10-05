# Desktop

```cpp
#include <voxel/desktop.hpp>
```

`voxel/app.hpp` includes this header, so every app already has it. It exposes
the desktop capabilities the platform layer owns — file drop, cursor shapes,
clipboard, native file dialogs, window focus, display scale and the per-user
configuration directory — expressed in engine terms. No winit type appears here,
and none is needed to use it.

Everything in this header is only meaningful while `voxel::run` is driving the
window. Calls made before `run` creates the window, or after it returns, do
nothing and return empty values rather than failing.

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

```cpp
void set_cursor_shape(CursorShape shape);
```

Sets the cursor for the window until the next call. Shapes are created on
first use and released when `run` returns.

## `FileDrop`

| Field | Type | Meaning |
| --- | --- | --- |
| `path` | `std::filesystem::path` | The dropped file. |
| `position` | `Vec2` | Where it was dropped, in window coordinates. |

The engine delivers one `FileDrop` per file through
[`App::file_dropped`](engine.md).

## File dialogs

```cpp
struct FileFilter {
    std::string name;
    std::string pattern;
};

struct FileDialog {
    std::string title;
    std::filesystem::path directory;
    std::vector<FileFilter> filters;
    bool allow_many{false};
};

using FileDialogResult =
    std::function<void(std::span<const std::filesystem::path>)>;

void show_open_file_dialog(const FileDialog& dialog, FileDialogResult result);
void show_save_file_dialog(const FileDialog& dialog, FileDialogResult result);
void show_open_folder_dialog(const FileDialog& dialog, FileDialogResult result);
```

The dialogs are native and asynchronous: the call returns immediately and the
result is delivered later. The engine drains completed dialogs once per frame,
before `update`, so the callback always runs on the main thread between frames
and may safely touch the scene. A cancelled dialog delivers an empty span.

`FileFilter::pattern` is a semicolon-separated list of extensions without
dots, for example `"prefab"` or `"vox;prefab"`. An empty `directory` lets the
system choose where to start.

## Clipboard

```cpp
[[nodiscard]] std::string clipboard_text();
bool set_clipboard_text(std::string_view text);
```

Reads and writes the system clipboard as UTF-8. `clipboard_text` returns an
empty string when the clipboard holds no text.

## Window

```cpp
[[nodiscard]] bool window_focused() noexcept;
void raise_window();
void request_quit();
void set_window_title(std::string_view title);
enum class DisplayMode : std::uint8_t { Windowed, Borderless, Fullscreen };
struct DisplaySize { int width{}; int height{}; };
bool set_display_mode(DisplayMode mode, DisplaySize size);
[[nodiscard]] DisplayMode display_mode() noexcept;
[[nodiscard]] DisplaySize desktop_size() noexcept;
[[nodiscard]] float display_scale() noexcept;
```

`window_focused` reports whether the window has input focus, which is what an
application polls to notice that it has been away and should rescan the files
it depends on. It must not be used to decide whether an embedded child window
is shown: the child takes focus from its parent, so tying visibility to focus
oscillates every frame. `window_handle` is this window's native handle, to be
handed to a child process through [`WindowConfig::embed_handle`](window.md). `request_quit` asks the engine to leave its frame loop as if the
window had been closed: the current frame finishes, then `run` returns 0.
`raise_window` brings the window to the front, which is what an editor does
when something asks it to show itself rather than start a second copy.
`set_display_mode` changes the running window. `Windowed` is a bordered window of
the given size and `Borderless` the same without a border; both leave fullscreen
first, wait for the window manager to finish, then ask for the size again until
the window has it, up to four times. `Fullscreen` covers the display at its
desktop resolution and never changes the video mode, so a monitor never
stretches the picture; its `size` argument is ignored. It returns false when
there is no window or the platform refused, and `display_mode` is the last mode
it applied. `window_size` is the window's real size in pixels, which is what to
check after asking, because a window manager may not give the requested size.
The renderer follows the resize on its own, but a frame or two pass before the
swapchain matches, so an application that measures should wait. `desktop_size`
is the resolution of the display the window is on.

`set_render_resolution` makes the renderer draw at a size that is not the
window's. The picture is scaled into the window with its aspect ratio kept and
black bars where the shapes differ, so 2560 by 1440 in a 5120 by 1440 fullscreen
window is centred with a bar on each side, and the user interface still draws at
the window's own resolution on top. A size of 0 by 0, the default, renders at the
window's size. `render_resolution` returns the request. The camera's aspect ratio
and `FrameInfo::aspect_ratio` follow the render resolution. `display_scale` is the system scale factor of the display the window is on, and
is 1 when there is no window.

## Embedding another process

```cpp
struct WindowRect {
    int x{};
    int y{};
    int width{};
    int height{};
};

[[nodiscard]] bool embedding_supported() noexcept;
bool place_embedded_window(std::uint64_t process_id, const WindowRect& rect,
                           bool visible,
                           std::span<const WindowRect> cutouts = {});
void release_embedded_window(std::uint64_t process_id);
```

Positions another process's main window over a rectangle of this window's
client area, which is how a tool displays a program it launched inside one of
its own panels. The child process must have been started with
[`WindowConfig::embed_handle`](window.md) set to this process's
[`window_handle`](#window), which makes its window borderless and owned by
this one.

`rect` is in client coordinates of this window, the same space a user
interface lays out in. `process_id` comes from [`Process::id`](process.md).
The window is located by process id on first use and then remembered, so
calling this every frame is cheap: nothing is issued unless the rectangle or
visibility actually changed. Pass `visible` as false to hide the child without
stopping it, and call `release_embedded_window` when the process ends.

Returns false when the process has no window yet, which is normal for the
first frames after launching it, and when the platform has no implementation.
`embedding_supported` reports the latter up front; embedding is implemented on
Windows, and on Linux when the session runs through X11. Wayland has no
protocol for hosting another client's window, so a window that intends to host
one asks for the X11 backend through
[`WindowConfig::embed_host`](window.md).

`cutouts` are rectangles, in the same client coordinates as `rect`, cut out of
the child window so what is behind them shows through. The child is a real
window on top of ours, so without this nothing the parent draws over it is
visible - a menu or a dropdown opened above an embedded window would be hidden
by it. Pass the rectangles of whatever the parent needs to draw on top, and an
empty span to clear them.

The child keeps its own window, process and swapchain: this moves that window,
it does not draw into ours. A child that stops responding therefore cannot
block the parent's interface.

## Configuration directory

```cpp
[[nodiscard]] std::filesystem::path
preference_directory(std::string_view organization,
                     std::string_view application);
[[nodiscard]] std::filesystem::path executable_path();
```

The per-user directory an application may write its own settings into,
created if it does not exist. This is where settings belonging to the
application itself go, never into a project's source tree.

`executable_path` is the absolute path of the running program, which is what a
tool uses to launch a second copy of itself in another mode rather than
depending on some other binary being present. It returns an empty path if the
platform cannot report it.

## Opening a path

| Function | Notes |
| --- | --- |
| `bool open_path(const std::filesystem::path& path)` | Opens a file or folder with whatever the desktop has registered for it. False when the path does not exist or the desktop refused. |
| `bool reveal_path(const std::filesystem::path& path)` | Shows the path in the desktop's file manager, selected where the platform supports it. |

These exist so a tool can hand a source file to the editor a person already
uses, rather than growing a text editor of its own. Nothing is assumed about
which application answers.

## Example

```cpp
void MyApp::update(const voxel::AppContext&, const voxel::FrameInfo&) {
    if (open_requested_) {
        open_requested_ = false;
        voxel::FileDialog dialog;
        dialog.title = "Open Scene";
        dialog.filters.push_back(voxel::FileFilter{"Prefab", "prefab"});
        voxel::show_open_file_dialog(
            dialog, [this](std::span<const std::filesystem::path> paths) {
                for (const std::filesystem::path& path : paths) {
                    open(path);
                }
            });
    }
}

void MyApp::file_dropped(const voxel::FileDrop& drop) {
    open(drop.path);
}
```

See also: [Engine entry point](engine.md), [Process](process.md),
[Window](window.md).
