# Window

```cpp
#include <voxel/window.hpp>
```

`voxel/engine.hpp` includes this header. `WindowConfig` is what a game passes
to [`voxel::run`](engine.md) to describe the window the engine opens. The
engine holds the defaults; the game overrides the fields it cares about. The
values are read once, while `run` creates the window, and are not consulted
again.

## `WindowConfig`

| Field | Type | Default | Meaning |
| --- | --- | --- | --- |
| `title` | `const char*` | `"Voxel"` | Window title. Not copied, so it must outlive the call to `run`. |
| `width` | `int` | `1152` | Window width in logical pixels. Must be positive. |
| `height` | `int` | `648` | Window height in logical pixels. Must be positive. |
| `mode` | `WindowMode` | `Windowed` | How the window opens. |
| `resizable` | `bool` | `true` | Whether the user can resize the window. |
| `borderless` | `bool` | `false` | Whether the window opens without a title bar or border. |
| `always_on_top` | `bool` | `false` | Whether the window stays above other windows. |
| `embed_handle` | `std::uintptr_t` | `0` | A native window handle from [`voxel::window_handle`](desktop.md) in another process. Non-zero opens the window borderless and owned by that handle, so it floats above the owner, stays out of the taskbar and closes with it. The owner then positions it with [`place_embedded_window`](desktop.md). Zero opens a normal top-level window. |
| `embed_host` | `bool` | `false` | This window will host other processes' windows over its own panels. On Linux it asks for the X11 backend, which is the only one that can host them; elsewhere it changes nothing. Set it before the window is created, and a `WINIT_UNIX_BACKEND` in the environment still wins. |

The size is in logical pixels, not device pixels. The window is created for
high pixel density, so on a display with a scale factor of 2 a 1920 by 1080
window renders 3840 by 2160 pixels, and every pass pays for them. `FrameInfo`
reports the current drawable aspect ratio, while `Input::mouse_position_ndc()`
uses the logical size to map the pointer into the same normalized viewport.

The defaults are a 16:9 window that still fits, with room for system chrome, on
a 1366 by 768 display.

A non-positive `width` or `height` makes `run` fail before the window is
created: it logs the error and returns 1.

## `WindowMode`

| Value | Meaning |
| --- | --- |
| `Windowed` | A normal window of the requested size. |
| `Maximized` | Filled to the work area of the screen, keeping the title bar. |
| `Fullscreen` | Borderless fullscreen at the desktop resolution. `width` and `height` are still the size the window returns to when it leaves fullscreen. |

`resizable` still applies in `Maximized`.

## Example

```cpp
#include <voxel/engine.hpp>

int main() {
    DemoApp app;
    const voxel::WindowConfig window{.title = "Demo",
                                     .width = 1920,
                                     .height = 1080,
                                     .mode = voxel::WindowMode::Windowed};
    return voxel::run(app, window);
}
```

Calling `voxel::run(app)` without a config opens the default window.

See also: [Engine entry point](engine.md), [Camera](scene/camera.md).
