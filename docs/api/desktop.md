# Desktop

```cpp
#include <voxel/desktop.hpp>
```

`voxel/app.hpp` includes this header, so every app already has it. It exposes
the desktop capabilities the platform layer owns — file drop, cursor shapes,
clipboard, native file dialogs, window focus, display scale and the per-user
configuration directory — expressed in engine terms. No SDL type appears here,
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
void request_quit();
void set_window_title(std::string_view title);
[[nodiscard]] float display_scale() noexcept;
```

`window_focused` reports whether the window has input focus, which is what an
application polls to notice that it has been away and should rescan the files
it depends on. `request_quit` asks the engine to leave its frame loop as if the
window had been closed: the current frame finishes, then `run` returns 0.
`display_scale` is the system scale factor of the display the window is on, and
is 1 when there is no window.

## Configuration directory

```cpp
[[nodiscard]] std::filesystem::path
preference_directory(std::string_view organization,
                     std::string_view application);
```

The per-user directory an application may write its own settings into,
created if it does not exist. This is where settings belonging to the
application itself go, never into a project's source tree.

## Example

```cpp
void MyApp::update(voxel::Scene&, const voxel::FrameInfo&) {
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
