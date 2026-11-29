# Getting started

## Requirements

- Rust 1.100 or newer with `cargo`
- GNU Make
- A GPU driver wgpu can use: Vulkan on Linux and Windows, DirectX 12 as the
  fallback on Windows, Metal on macOS
- On Linux, the ALSA development headers for the audio output device (cpal)

The renderer is wgpu and the window winit, both built by Cargo with the rest of
the workspace in `crates/`; the first build downloads them and the other crates
`Cargo.lock` pins. Shaders are WGSL inside the `voxel_render` crate and compiled
by wgpu when a pipeline is built, so no shader compiler or graphics SDK is
needed.

`WGPU_BACKEND` (`vulkan`, `dx12`, `metal`) limits the backends wgpu may pick.
`WGPU_VALIDATION=1` turns on wgpu's validation and, on Vulkan, the Khronos
validation layer when it is installed.

### Linux

winit opens a Wayland or an X11 window, loading the client libraries at run
time, and wgpu loads the Vulkan loader the same way, so nothing beyond the
driver and the ALSA headers has to be installed to build. Hosting another
process's window inside the editor's Game tab needs X11; with
`WindowConfig::embed_host` set the editor asks winit for its X11 backend
whenever `DISPLAY` is set, through XWayland on a Wayland desktop.

### Windows

wgpu renders through Vulkan or DirectX 12, whichever adapter it finds first.

### macOS

wgpu renders through Metal; no Vulkan loader or MoltenVK is involved.

```sh
brew install rust
```

## Commands

```sh
make run                 # Build and start the editor (cargo run --release -p voxel_editor)
make debug               # Build and start a debug editor
make build               # Build the editor without running it
make build TARGET=cli    # Build the command-line front end (target/debug/voxel)
make env                 # cargo install the CLI and the editor
make fmt                 # cargo fmt --all
make lint                # rustfmt check and clippy with warnings denied
make test                # cargo test --workspace
cargo build --workspace  # Build every crate
```

`make build` accepts exactly `TARGET=editor` (the default) and `TARGET=cli`.
Cargo commands run at the repository root, which is the workspace. The tests are
headless:

```sh
cargo test -p voxel_editor
cargo test -p voxel_cli
```

The editor can also render itself without a window, for a look on a machine with
no display: `voxel_editor <project> --capture out.png --frames 6 --size 1600x900`.
The options are in [the editor guide](editor.md#running-it).

## Profiling

A debug build carries debug overhead and an unoptimised renderer, so its
timings say nothing about release performance. Profile a release build of the
game with `--profile <file.vprof>`; the capture holds the CPU zones of the frame
loop (`frame`, `events`, `update`, `ui`, `submit interface`, `draw`), the GPU
zones of the passes described in [Rendering](rendering.md) (`primary`,
`lighting`, `visibility`, `temporal`, `atrous`, `fog` and `composite` among
others, all under a per-frame `frame` zone) and the counters. `voxel profile`
reads it. [Profiling](profiling.md) lists the zones.

## A minimal game

A game is a Cargo project that depends on `voxel_engine`. It implements
`App` and hands it, a `ComponentRegistry` and `RunOptions` to `run`. `start`
runs once before the first frame; `update` runs once per rendered frame. Both
receive an `AppContext` with the `Scene`, the
[`Runtime`](api/scene/scene-runtime.md) and the project's
[`AssetLibrary`](api/asset-library.md). `RunOptions::window` chooses the size,
title and mode of the window ([`WindowConfig`](api/window.md)); the default is a
1152 by 648 window.

```toml
[package]
name = "minimal"
version = "0.1.0"
edition = "2024"

[workspace]

[dependencies]
voxel_engine = { path = "path/to/voxel/crates/voxel_engine" }
```

```rust
use std::process::ExitCode;

use voxel_engine::grid::{CellBox, Color, Coord, Dims, Material};
use voxel_engine::math::projection::ClipRange;
use voxel_engine::prelude::*;
use voxel_engine::render::LightKind;
use voxel_engine::{RunOptions, run};

/// A game that builds a floor, a camera and a sun in code.
struct Minimal;

impl App for Minimal {
    /// Builds the scene once before the first frame.
    fn start(&mut self, context: &mut AppContext<'_>) -> EngineResult {
        let scene = &mut *context.scene;
        let grid_handle = scene.create_voxel_grid_at(Dims { x: 8, y: 4, z: 8 }, Vec3::ZERO)?;
        if let Some(grid) = scene.voxel_grid_mut(grid_handle) {
            grid.set_material(
                1,
                Material {
                    color: Color {
                        r: 0.8,
                        g: 0.4,
                        b: 0.2,
                    },
                    ..Material::default()
                },
            );
            grid.fill(
                CellBox {
                    min: Coord { x: 0, y: 0, z: 0 },
                    max: Coord { x: 7, y: 0, z: 7 },
                },
                1,
            )
            .map_err(|error| format!("cannot fill the floor: {error:?}"))?;
        }

        let camera_handle = scene.create_camera()?;
        if let Some(camera) = scene.camera_mut(camera_handle) {
            camera.set_perspective(
                60.0,
                ClipRange {
                    z_near: 0.05,
                    z_far: 100.0,
                },
            );
            camera.look_at_from(
                Vec3::new(2.0, 1.5, 2.0),
                Vec3::new(0.4, 0.0, 0.4),
                Vec3::new(0.0, 1.0, 0.0),
            );
        }
        scene.set_current_camera(camera_handle)?;

        let sun = scene.create_light_on_new_entity(LightKind::Directional)?;
        if let Some(light) = scene.light_mut(LightKind::Directional, sun) {
            light.set_direction(Vec3::new(0.6, -0.45, 0.65));
            light.set_energy(0.6);
        }
        Ok(())
    }

    /// Runs once per rendered frame.
    fn update(&mut self, _context: &mut AppContext<'_>, _frame: &FrameInfo) -> EngineResult {
        Ok(())
    }
}

/// Runs the game in a default window.
fn main() -> ExitCode {
    run(&mut Minimal, ComponentRegistry::new(), &RunOptions::default())
}
```

The grid is 8 by 4 by 8 voxels, so at 0.1 m per voxel it spans 0.8 m on the
horizontal axes. Material 0 is empty, so only the material 1 floor is solid.

A game that the editor opens usually builds nothing in code at all: it
registers its [behaviour types](api/scene/behavior.md) and lets `run` load the
scene named by `--scene`, which the editor passes when it launches the game.
The schema export must come first, so `--voxel-export-schema` can write the
[game schema](api/authoring/game-schema.md) without opening a window.

```rust
fn main() -> ExitCode {
    let mut registry = ComponentRegistry::new();
    behaviors::register_all(&mut registry);
    let arguments: Vec<String> = std::env::args_os()
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect();
    match export_schema_if_requested(&registry, &arguments) {
        Ok(true) => return ExitCode::SUCCESS,
        Ok(false) => {}
        Err(problem) => {
            eprintln!("{problem}");
            return ExitCode::FAILURE;
        }
    }
    let options = parse_run_options(std::env::args_os());
    run(&mut Game, registry, &options)
}
```

`make run`, then **File, New Project** writes exactly that project: a
`Cargo.toml` depending on the `voxel_engine` crate, a `src/main.rs` that
registers `src/behaviors/mod.rs`, a `project.voxel` naming the built executable
(`target/release/<name>`) and the startup scene, a `.gitignore` for `target/`,
and an empty `scenes/main.scene`.

To ship it, choose **Project, Publish Game...** in the editor, or run
`voxel project publish <directory>` in the project: either builds the game and
writes the executable, named after the project, a `project.voxel` and
`assets.pak`, a pack of the scenes and everything they refer to, into the
directory you name. Running that executable starts the game, from anywhere and
without arguments. See [Publishing](api/project.md#publishing).

## Where to go next

- [Window](api/window.md) sets the size, title and mode of the window.
- [Scene](api/scene/scene.md) creates and destroys everything a frame draws.
- [Camera](api/scene/camera.md) and [Light](api/scene/light.md) are what game
  code moves each frame.
- [Authoring](authoring.md) explains entities, components, scenes, prefabs and
  the behaviour lifecycle.
