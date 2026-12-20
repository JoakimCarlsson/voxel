# Engine entry point

```rust
use voxel_engine::prelude::*;
use voxel_engine::{parse_run_options, run};
```

`voxel_engine` is the only crate a game depends on. Its `prelude` brings in the
app, behaviour and scene types a game writes against, among them
`VoxelBodyConfig` and the `BodyKind` it names, and the crate re-exports the
rest of the engine by name: `animation`, `audio`, `document`, `grid`, `math`,
`particles`, `physics`, `render` and `ui`.

## `run`

```rust
pub fn run(app: &mut dyn App, registry: ComponentRegistry, options: &RunOptions) -> ExitCode;
pub fn run_with_window(app: &mut dyn App, registry: ComponentRegistry, window: WindowConfig) -> ExitCode;
```

Opens the window, creates the wgpu device and renderer, constructs a `Scene`, an
[`AssetLibrary`](asset-library.md) rooted at the project directory and a
[`Runtime`](scene/scene-runtime.md), loads the startup scene when one is given,
asks the app to configure its input map, calls `app.start` once, then drives the
frame loop until the window closes. `run_with_window` is `run` with default
options and the given window.

Each fixed step runs the application's `fixed_update`, then the behaviour fixed
updates, then `Scene::step_physics`, then that step's physics and destruction
events, at most `max_steps_per_frame` times (2 by default, in the physics
settings). Each frame then runs `app.update`, the behaviour frame updates, the
user interface, the structural boundary where destruction and spawning are
flushed, transform resolution, interpolation, audio submission and the draw.

Returns `ExitCode::SUCCESS` on a clean exit and `ExitCode::FAILURE` after a
fatal error, which is written to standard error as `voxel: <message>` before
returning. A failing `App` or `Behavior` callback ends the loop and is such an
error, and so is a scene that fails to load; its message names the cause.

The engine owns the scene, the library and the runtime. They are dropped with
the renderer after the loop ends, after the behaviours have been torn down, so
a game must not keep handles to scene objects past the end of `run`.

The `registry` is the game's `ComponentRegistry`: `run` takes it by value, so
register every behaviour first.

Nothing in the simulation needs a window or a graphics device. A game or tool
can drive the same steps itself with `voxel_engine::Simulation`, which holds the
scene, runtime, assets and input and exposes one method per step of the frame.

## `RunOptions`

| Field | Meaning |
| --- | --- |
| `window: WindowConfig` | Read once during window creation. |
| `project_root: PathBuf` | The asset root. Empty uses the asset root of the `project.voxel` beside the executable, which a [published game](project.md#publishing) has and which is its asset pack, and the current directory without one. |
| `startup_scene: PathBuf` | Relative to the asset root. Empty starts in the startup scene of the `project.voxel` beside the executable when `project_root` is empty too, and otherwise with an empty scene. `parse_run_options` fills it from that `project.voxel` when neither `--project` nor `--scene` is given, so a [published game](project.md#publishing) sees the first scene chosen when publishing before it calls `run`. |
| `screenshot: PathBuf` | Empty writes nothing. Otherwise one frame is copied out of the renderer's colour attachment and written there as a PNG. |
| `screenshot_frame: u64` | The frame to capture after, which gives the scene time to load and settle. |
| `quit_after_screenshot: bool` | True by default. Leaves the frame loop once the file is written, which is what makes the capture usable from a script. |
| `max_frames: u64` | Zero runs until the window closes. Otherwise the loop ends after that many frames, whether or not anything was captured. |
| `profile: PathBuf` | Empty records nothing. Otherwise the startup record and every frame's CPU, GPU and worker zones and counters are written there as a `.vprof` capture, flushed a frame at a time. A path that cannot be opened is a startup failure. See [Profiling](../profiling.md). |
| `profile_warmup: u64` | Frames at the start to mark as warm-up: recorded, but left out of summaries, because they pay for pipeline creation and the first world build. |
| `headless: bool` | Renders with no window, no surface and no user interface. |
| `vsync: bool` | True by default, which presents in FIFO order. False asks for an immediate or mailbox present mode, so a windowed frame is not paced by the display. A headless run presents nothing and ignores it. |
| `fixed_frame_time: bool` | Advances every frame by a sixtieth of a second instead of the wall-clock delta, as a headless run does, so a windowed run steps the same physics as a headless one however long a frame takes. |
| `live_environment: bool` | Reads scene environment updates from standard input while the game runs. The editor enables this for Play. |

`RunOptions::default()` is a 1152 by 648 resizable window titled "Voxel",
synchronised to the display, that runs until the window closes.
`WindowConfig` is `voxel_window::WindowDescriptor`; see [Window](window.md).

The captured frame is the renderer's own output, not a picture of the window,
so it is unaffected by what is in front of the window or whether it has focus.
See [Image](image.md).

## Headless

`headless` runs the whole loop with no window at all. The renderer creates its
own colour image instead of a swapchain, needs no surface and no presentation,
and skips the user interface, so nothing an overlay draws can reach the capture
and the loop runs where no display does. Frames advance at a fixed sixtieth of a
second rather than at wall-clock speed, so a headless run of the same scene for
the same number of frames produces the same picture on every machine.
`WindowConfig::width` and `height` size the image; the rest of `WindowConfig` is
unread. Audio opens no device.

A headless run polls no events, so nothing closes it: give it a `screenshot`
with `quit_after_screenshot`, a `max_frames`, or an `App::wants_exit` that
turns true.

## `parse_run_options`

```rust
pub fn parse_run_options(arguments: impl IntoIterator<Item = OsString>) -> RunOptions;
```

Fills `RunOptions` from the arguments the editor and [the CLI](../cli.md) pass
when they launch a game, the program name first: `--project`, `--scene`,
`--screenshot`, `--after`, `--frames`, `--headless`, `--no-vsync`,
`--fixed-frame-time`, `--live-environment`, `--width`, `--height`, `--wid` (the native handle of a
window to embed in, which sets `window.embed_parent`), `--profile` and
`--profile-warmup`. `--width` and `--height` default to 1280 and 720, not the
`WindowConfig` defaults. Unknown arguments are ignored, so a game is free to
read its own alongside these. The project template's `main` calls it and then
overrides what it cares about, such as the window title.

`project_root` stays empty unless `--project` is given, which makes `run` use the
working directory: that is how a launched game finds its project, because the
editor and the CLI start it in the asset root and neither passes a project path.
`--project` is still read so a game can be started from anywhere by hand. A
[published game](project.md#publishing) needs neither: `run` finds the
`project.voxel` beside the executable, mounts the asset pack it names as the
asset root and starts in its startup scene, wherever it is started from. A
pack that cannot be mounted is a startup failure.

## Game schema export

`export_schema_if_requested(&registry, &arguments)` writes the game's component
schema and returns `Ok(true)` when the command line carries
`--voxel-export-schema <file>`, in which case `main` returns without starting
the game. This is how the editor learns a game's component types without
loading game code. See [Game schema](authoring/game-schema.md).

## `AppContext`

| Member | Meaning |
| --- | --- |
| `scene: &mut Scene` | The [scene](scene/scene.md), `voxel_stage::Stage`. Its `ui()` is the engine-owned control tree the game builds its interface in. See [Ui](ui/ui.md). |
| `runtime: &mut Runtime` | Spawning, scene transitions and behaviour lookup. |
| `assets: &mut AssetLibrary` | Rooted at `RunOptions::project_root`. |
| `input: &InputState` | The input state of the frame: actions, keys and the mouse. See [Input](input.md). |

## `App`

The trait a game implements. `run` calls into it; it never calls back into
`run`. Every callback that can fail returns `EngineResult`, and an `Err` ends the
loop and is reported as the reason the run failed.

| Member | Meaning |
| --- | --- |
| `fn configure_input(&mut self, input_map: &mut InputMap)` | Called once before `start`. Add named bindings here. The default does nothing. |
| `fn start(&mut self, context: &mut AppContext<'_>) -> EngineResult` | Required. Called once after the startup scene is loaded, before the first frame. Create cameras, voxel grids and lights here, and set the current camera. |
| `fn fixed_update(&mut self, context: &mut AppContext<'_>, frame: &FixedFrameInfo) -> EngineResult` | Called once per fixed physics step, before the behaviours' fixed update. The default does nothing. |
| `fn update(&mut self, context: &mut AppContext<'_>, frame: &FrameInfo) -> EngineResult` | Required. Called once per rendered frame, after input polling and physics steps and before the behaviours' update and the draw. |
| `fn file_dropped(&mut self, drop: &FileDrop)` | Called once per file dropped onto the window from the desktop, while events are being drained. See [`FileDrop`](desktop.md). The default does nothing. |
| `fn simulates_physics(&self) -> bool` | Whether the engine runs fixed physics steps at all. True by default. A tool that previews a scene without playing it returns false, which skips the whole fixed-step block: no `fixed_update`, no `Scene::step_physics`, and the accumulator stays at zero so nothing discharges in a burst when it is turned back on. |
| `fn plays_animation(&self) -> bool` | Whether authored animation runs. True by default, which advances every animation player once per frame inside `Runtime::update` and delivers its events. A previewing tool returns false: clips stay inert authored data and the tool scrubs them itself. |
| `fn plays_particles(&self) -> bool` | Whether particle emitters simulate. True by default, which advances every emitter once per frame inside `Runtime::update`, after the behaviours. A previewing tool keeps the default: particles write nothing back to the scene, so they preview live. |
| `fn plays_audio(&self) -> bool` | Whether the scene's audio is heard. True by default, which opens an output device and submits source, listener and zone state every frame. A previewing tool returns false: no device is opened, the scene's audio world is suspended and submission is skipped, so authored sources sit inert the way authored physics bodies do and anything the tool auditions is its own. |
| `fn wants_exit(&self) -> bool` | Checked at the end of every frame; returning true leaves the frame loop the way closing the window does, which is the only way to end a headless run whose length the app decides. False by default. |

Neither `fixed_update` nor `update` is called while the window is minimized or
its surface is zero-sized, so `update` never runs for a frame that is not drawn.

A scene with no current camera renders the background only. Lights, grids and
environment settings applied in `update` take effect the same frame.

## `FrameInfo`

| Field | Type | Meaning |
| --- | --- | --- |
| `elapsed_seconds` | `f64` | Seconds since the first frame. |
| `delta_seconds` | `f32` | Seconds the frame advances by, clamped to 0.25 to survive long stalls. |
| `frame_index` | `u64` | Counts rendered frames from 0. |
| `physics_steps` | `u32` | Fixed physics steps run this frame, usually 1 at 60 Hz, 0 when a frame arrives early. |
| `physics_alpha` | `f32` | How far the frame sits between the last fixed step and the next, from 0 to 1. Blend anything advanced in `fixed_update` against its previous value by this before handing it to a camera; rigid-body interpolation does not cover game-owned state. See [Physics](../physics.md). |
| `aspect_ratio` | `f32` | Width over height of the render resolution. Use with camera projection queries. |

`FixedFrameInfo` carries `elapsed_seconds: f64`, `step_seconds: f32` and
`step_index: u64`, the number of steps the physics world has taken before this
one.

## Example

```rust
use std::process::ExitCode;

use voxel_engine::math::projection::ClipRange;
use voxel_engine::prelude::*;
use voxel_engine::{parse_run_options, run};

#[derive(Default)]
struct DemoApp {
    camera: Handle,
}

impl App for DemoApp {
    fn start(&mut self, context: &mut AppContext<'_>) -> EngineResult {
        self.camera = context.scene.create_camera()?;
        if let Some(camera) = context.scene.camera_mut(self.camera) {
            camera.set_perspective(60.0, ClipRange { z_near: 0.05, z_far: 100.0 });
        }
        context.scene.set_current_camera(self.camera)?;
        Ok(())
    }

    fn update(&mut self, context: &mut AppContext<'_>, frame: &FrameInfo) -> EngineResult {
        let t = frame.elapsed_seconds as f32;
        if let Some(camera) = context.scene.camera_mut(self.camera) {
            camera.look_at_from(
                Vec3::new(t.cos() * 3.0, 2.0, t.sin() * 3.0),
                Vec3::new(0.8, 0.3, 0.8),
                Vec3::new(0.0, 1.0, 0.0),
            );
        }
        Ok(())
    }
}

fn main() -> ExitCode {
    let mut registry = ComponentRegistry::new();
    behaviors::register_all(&mut registry);
    let mut options = parse_run_options(std::env::args_os());
    options.window.title = "Demo".to_owned();
    options.window.width = 1920;
    options.window.height = 1080;
    run(&mut DemoApp::default(), registry, &options)
}
```

See also: [Window](window.md), [Scene](scene/scene.md),
[Scene runtime](scene/scene-runtime.md), [Behavior](scene/behavior.md),
[Camera](scene/camera.md), [Input](input.md), [Desktop](desktop.md),
[Process](process.md), [Profiler](core/profiler.md),
[Getting started](../getting-started.md).
