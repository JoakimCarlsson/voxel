# Window

```rust
use voxel_engine::{WindowConfig, WindowMode};
```

`WindowConfig` is what a game passes to [`run_with_window`](engine.md), or sets
in [`RunOptions::window`](engine.md), to describe the window the engine opens.
It is an alias of `voxel_window::WindowDescriptor`. The engine holds the
defaults through `Default`; the game overrides the fields it cares about. The
values are read once, while the engine creates the window, and are not
consulted again.

## `WindowConfig`

| Field | Type | Default | Meaning |
| --- | --- | --- | --- |
| `title` | `String` | `"Voxel"` | Window title. |
| `width` | `u32` | `1152` | Window width in logical pixels. Must be non-zero. |
| `height` | `u32` | `648` | Window height in logical pixels. Must be non-zero. |
| `mode` | `WindowMode` | `Windowed` | How the window opens. |
| `resizable` | `bool` | `true` | Whether the user can resize the window. |
| `borderless` | `bool` | `false` | Whether the window opens without a title bar or border. |
| `always_on_top` | `bool` | `false` | Whether the window stays above other windows. |
| `embed_parent` | `u64` | `0` | A native window handle from [`desktop::window_handle`](desktop.md) in another process. Non-zero opens the window borderless and owned by that handle, so it floats above the owner, stays out of the taskbar and closes with it. The owner then positions it with [`place_embedded_window`](desktop.md). Honoured on X11 and Windows. Zero opens a normal top-level window. |
| `embed_host` | `bool` | `false` | This window will host other processes' windows over its own panels. On Linux, where both X11 and Wayland are available, it asks for the X11 backend, which is the only one that can host them; elsewhere it changes nothing. Set it before the window is created, and a `WINIT_UNIX_BACKEND` in the environment still wins. |

The size is in logical pixels, not device pixels. The window is created for
high pixel density, so on a display with a scale factor of 2 a 1920 by 1080
window renders 3840 by 2160 pixels, and every pass pays for them.
`FrameInfo::aspect_ratio` reports the current drawable aspect ratio, while
`InputState::mouse_position_ndc()` uses the logical size to map the pointer
into the same normalized viewport.

The defaults are a 16:9 window that still fits, with room for system chrome, on
a 1366 by 768 display.

A zero `width` or `height` makes the run fail before the window is created: it
writes the error to standard error and returns `ExitCode::FAILURE`.

## `WindowMode`

| Value | Meaning |
| --- | --- |
| `Windowed` | A normal window of the requested size. |
| `Maximized` | Filled to the work area of the screen, keeping the title bar. |
| `Fullscreen` | Borderless fullscreen at the desktop resolution. `width` and `height` are still the size the window returns to when it leaves fullscreen. |

`resizable` still applies in `Maximized`.

## Example

```rust
fn main() -> ExitCode {
    let window = WindowConfig {
        title: "Demo".to_owned(),
        width: 1920,
        height: 1080,
        mode: WindowMode::Windowed,
        ..WindowConfig::default()
    };
    run_with_window(&mut DemoApp, registry(), window)
}
```

Calling `run` with `RunOptions::default()` opens the default window.

## Lower level

`voxel_window` owns the winit event loop, and the engine drives it: `EventPump`
creates the window and is pumped once per frame without ever being handed
control. A game does not use these types; it uses
[`desktop`](desktop.md), which wraps the shared `Window` the pump created. The
crate also holds `Process` ([Process](process.md)), the clipboard and
per-user directories, native file dialogs, and the embedding of another
process's window over a rectangle.

See also: [Engine entry point](engine.md), [Camera](scene/camera.md).
