# Engine entry point

```cpp
#include <voxel/engine.hpp>
```

`voxel/engine.hpp` is the only header a game must include. It pulls in
`voxel/app.hpp`, which in turn exposes the whole scene API, and
`voxel/window.hpp`.

## `voxel::run`

```cpp
[[nodiscard]] int run(App& app);
[[nodiscard]] int run(App& app, const WindowConfig& window);
[[nodiscard]] int run(App& app, const RunOptions& options);
```

Opens the window, creates the wgpu device and renderer, constructs a `Scene`,
an [`AssetLibrary`](asset-library.md) rooted at the project directory and a
[`SceneRuntime`](scene/scene-runtime.md), loads the startup scene when one is
given, asks the app to configure its input map, calls `app.start(context)`
once, then drives the frame loop until the window closes.

Each fixed step runs the application's `fixed_update`, then the behaviour fixed
updates, then `Scene::step_physics`, then that step's physics and destruction
events, at most `PhysicsSettings::max_steps_per_frame` times. Each frame then
runs `app.update`, the behaviour frame updates, the user interface, the
structural boundary where destruction and spawning are flushed, transform
resolution, interpolation and the draw.

Returns the process exit code: 0 on a clean exit, 1 after a fatal error, which
is written to standard error before returning. A scene that fails to load is fatal and
its message names the cause.

The engine owns the `Scene`, the library and the runtime. They are destroyed
with the renderer after the loop ends, so a game must not keep references to
scene objects past the end of `run`.

## `RunOptions`

| Field | Meaning |
| --- | --- |
| `WindowConfig window` | Read once during window creation. |
| `std::filesystem::path project_root` | The asset root. Defaults to the current directory. |
| `std::filesystem::path startup_scene` | Relative to the asset root. Empty starts with an empty scene. |
| `std::filesystem::path screenshot` | Empty writes nothing. Otherwise one frame is copied out of the renderer's colour attachment and written there as a PNG. |
| `std::uint64_t screenshot_frame` | The frame to capture after, which gives the scene time to load and settle. |
| `bool quit_after_screenshot` | True by default. Leaves the frame loop once the file is written, which is what makes the capture usable from a script. |
| `std::uint64_t max_frames` | Zero runs until the window closes. Otherwise the loop ends after that many frames, whether or not anything was captured. |
| `std::filesystem::path profile` | Empty records nothing. Otherwise the startup record and every frame's CPU, GPU and worker zones and counters are written there as a `.vprof` capture, flushed a frame at a time. A path that cannot be opened is a startup failure. See [Profiling](../profiling.md). |
| `std::uint64_t profile_warmup` | Frames at the start to mark as warm-up: recorded, but left out of summaries, because they pay for pipeline creation and the first world build. |
| `bool headless` | Renders with no window, no surface and no user interface. |
| `bool vsync` | True by default, which presents in FIFO order. False asks for an immediate or mailbox present mode, so a windowed frame is not paced by the display. A headless run presents nothing and ignores it. |
| `bool fixed_frame_time` | Advances every frame by a sixtieth of a second instead of the wall-clock delta, as a headless run does, so a windowed run steps the same physics as a headless one however long a frame takes. |

The captured frame is the renderer's own output, not a picture of the window,
so it is unaffected by what is in front of the window or whether it has focus.
See [Image](image.md).

## Headless

`headless` runs the whole loop with no window at all. The renderer creates its
own colour image instead of a swapchain, needs no surface and no presentation,
and skips the user interface, so nothing an overlay draws can reach the
capture and the loop runs where no display does. Frames advance at a fixed
sixtieth of a second rather than at wall-clock speed, so a headless run of the
same scene for the same number of frames produces the same picture on every
machine. `WindowConfig::width` and `height` size the image; the rest of
`WindowConfig` is unread.

A headless run polls no events, so nothing closes it: give it a `screenshot`
with `quit_after_screenshot`, a `max_frames`, or an `App::wants_exit` that
turns true.

## `voxel::parse_run_options`

```cpp
[[nodiscard]] RunOptions parse_run_options(int argc, char** argv);
```

Fills `RunOptions` from the arguments the editor and [the CLI](../cli.md) pass
when they launch a game: `--project`, `--scene`, `--screenshot`, `--after`,
`--frames`, `--headless`, `--no-vsync`, `--fixed-frame-time`, `--width`,
`--height`, `--wid`, `--profile` and `--profile-warmup`. `--width` and `--height` default to 1280 and 720, not the `WindowConfig` defaults. Unknown arguments
are ignored, so a game is free to read its own alongside these. The project
template's `main` calls it and then overrides what it cares about, such as the
window title.

`project_root` defaults to the working directory, which is how a launched game
finds its project: the editor and the CLI start it in the asset root and
neither passes a project path. `--project` is still read so a game can be
started from anywhere by hand.

## `AppContext`

| Member | Meaning |
| --- | --- |
| `Scene& scene` | |
| `SceneRuntime& runtime` | Spawning, scene transitions and behaviour lookup. |
| `AssetLibrary& assets` | Rooted at `RunOptions::project_root`. |
| `ui::Ui& ui` | The engine-owned control tree the game builds its interface in. See [Ui](ui/ui.md). |

## `App`

The interface a game implements. `run` calls into it; it never calls back into
`run`.

| Member | Meaning |
| --- | --- |
| `virtual void configure_input(InputMap& input_map)` | Called once before `start`. Add named bindings here. The default implementation does nothing. |
| `virtual void configure_ui()` | Called once after the Dear ImGui context and its backends exist and before the first frame. The app owns how the interface looks and behaves from here: configuration flags, the settings file path, fonts, style and palette. Guard the body with `VOXEL_IMGUI`; the default implementation does nothing, which leaves the engine's keyboard-navigation-only dark defaults with no settings file. |
| `virtual void start(const AppContext& context) = 0` | Called once before the first frame. Create cameras, voxel grids and lights here, and set the current camera. |
| `virtual void fixed_update(const AppContext& context, const FixedFrameInfo& frame)` | Called once per fixed physics step, before `update`. The default implementation does nothing. |
| `virtual void update(const AppContext& context, const FrameInfo& frame) = 0` | Called once per rendered frame, after input polling and physics steps and before the frame is drawn. Input is available through `Input::get()`. |
| `virtual void file_dropped(const FileDrop& drop)` | Called once per file dropped onto the window from the desktop, while events are being drained. See [`FileDrop`](desktop.md). The default implementation does nothing. |
| `virtual bool simulates_physics() const` | Whether the engine runs fixed physics steps at all. Returns true by default. An editor returns false, which skips the whole fixed-step block: no `fixed_update`, no `Scene::step_physics`, and the accumulator stays at zero so nothing discharges in a burst when it is turned back on. |
| `virtual bool plays_animation() const` | Whether authored animation runs. Returns true by default, which advances every animation player once per frame inside `SceneRuntime::update` and delivers its events. An editor returns false: clips stay inert authored data and the editor scrubs them itself. |
| `virtual bool plays_particles() const` | Whether particle emitters simulate. Returns true by default, which advances every emitter once per frame inside `SceneRuntime::update`, after the behaviours. The editor keeps the default: particles write nothing back to the scene, so they preview live in the Scene panel. |
| `virtual bool plays_audio() const` | Whether the scene's audio is heard. Returns true by default, which opens an output device and submits source, listener and zone state every frame. An editor returns false: no device is opened, the scene's audio world is suspended and `submit_scene_audio` is skipped, so authored sources sit inert the way authored physics bodies do and anything the editor auditions is its own. |
| `virtual bool wants_exit() const` | Checked at the end of every frame; returning true leaves the frame loop the way closing the window does, which is the only way to end a headless run whose length the app decides. Returns false by default. |
| `virtual ~App()` | Defaulted. |

`App` is not copyable. Neither method is called while the window is minimized
or its surface is zero-sized, so `update` never runs for a frame that is not
drawn.

There is exactly one Dear ImGui context and one window, and the engine creates
both, because the Dear ImGui pass draws with the renderer's device into its
swapchain and the platform side reads the window's events, size and cursor. An app
must not create a context of its own; it configures the engine's through
`configure_ui`.

A scene with no current camera renders the background only. Lights, grids and
environment settings applied in `update` take effect the same frame.

## `FrameInfo`

| Field | Type | Meaning |
| --- | --- | --- |
| `elapsed_seconds` | `double` | Wall-clock seconds since the first frame. |
| `delta_seconds` | `float` | Seconds since the previous `update`, clamped to 0.25 to survive long stalls. |
| `frame_index` | `std::uint64_t` | Counts rendered frames from 0. |
| `physics_steps` | `std::uint32_t` | Fixed physics steps run this frame, usually 1 at 60 Hz, 0 when a frame arrives early. |
| `physics_alpha` | `float` | How far the frame sits between the last fixed step and the next, from 0 to 1. Blend anything advanced in `fixed_update` against its previous value by this before handing it to a camera; rigid-body interpolation does not cover game-owned state. See [Physics](../physics.md). |
| `aspect_ratio` | `float` | Current drawable pixel width divided by height. Use with camera projection queries. |

## Example

```cpp
class DemoApp final : public voxel::App {
  public:
    void start(const voxel::AppContext& context) override {
        camera_ = context.scene.create_camera();
        context.scene.camera(camera_).set_perspective(
            60.0F, voxel::ClipRange{0.05F, 100.0F});
        context.scene.set_current_camera(camera_);
    }

    void update(const voxel::AppContext& context,
                const voxel::FrameInfo& frame) override {
        const float t = static_cast<float>(frame.elapsed_seconds);
        context.scene.camera(camera_).look_at_from(
            voxel::Vec3{std::cos(t) * 3.0F, 2.0F, std::sin(t) * 3.0F},
            voxel::Vec3{0.8F, 0.3F, 0.8F});
    }

  private:
    voxel::CameraHandle camera_{};
};

int main() {
    register_types(voxel::component_registry());
    DemoApp app;
    voxel::RunOptions options;
    options.window.width = 1920;
    options.window.height = 1080;
    return voxel::run(app, options);
}
```

See also: [Window](window.md), [Scene](scene/scene.md),
[Scene runtime](scene/scene-runtime.md), [Behavior](scene/behavior.md),
[Camera](scene/camera.md), [Input](input.md), [Desktop](desktop.md),
[Process](process.md), [Profiler](core/profiler.md),
[Getting started](../getting-started.md).
