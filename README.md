# Voxel

A C++23 voxel game engine and a Rust editor for it: a winit window backed by a wgpu swapchain that
raymarches 10 cm voxels from a game-controlled camera, with traced soft
shadows, ambient occlusion and a temporal denoiser, and a fixed-step
rigid-body physics world with box colliders that voxel grids can be attached
to. The engine and the game are separate CMake targets; the engine owns
platform and renderer lifetime and a `Scene` of cameras, voxel grids,
directional, point and spot lights, rigid and static bodies, and an
environment (sky, ambient, exposure, tonemapping) that the game fills in
through `voxel::App`. Geometry is authored in MagicaVoxel and composed into scenes of
entities that carry components, with reusable hierarchies saved as prefabs and
gameplay written as compiled C++ behaviour components.

The repository is the tool. The Rust workspace is at the root, with its crates in
`crates/`; the C++ engine lives under `cpp/`. `cpp/engine/` is the library a game links: the runtime
and the authored data model it loads, entities, components, scenes and prefabs
included. `crates/voxel_authoring` is the editing layer over it, undo history and the
session protocol, which no game links. The `voxel_editor` and `voxel_cli` crates
are the two programs built on it: the one a person drives and the one an agent
drives. The editor is Rust end to end, on its own UI toolkit `voxel_gui`.

A game is not part of this repository. A game is a
**project**: a directory of vox models, prefabs and scenes plus its own CMake
project, kept wherever its author keeps it, which the editor opens, edits and
plays. The editor opens a project, shows it live in the real engine, and writes the same files the
game loads. See [docs/editor.md](docs/editor.md).

The project is inspired by projects such as Teardown, Box3D, Godot and MagicaVoxel.

## Requirements

- CMake 3.25 or newer
- Ninja
- A C++23 compiler
- Rust 1.88 or newer with `cargo`
- clang-format, clang-tidy and run-clang-tidy
- GNU Make
- A GPU driver wgpu can use: Vulkan on Linux, Vulkan or DirectX 12 on
  Windows, Metal on macOS. No graphics SDK or shader compiler is needed. The
  exact packages are in [docs/getting-started.md](docs/getting-started.md).

## Run

```sh
make run    # Build and start the editor (cargo run --release -p voxel_editor)
make debug  # Build and start a debug editor
make build  # Build the editor without running it
make build TARGET=engine # Build only the standalone C++ engine
make build TARGET=cli # Build the command-line front end with cargo
make env    # Build the CLI and the editor and put them on the PATH
make profile # Build the engine with Tracy instrumentation
make fmt    # Format first-party Rust and C++
make lint   # Check formatting, run clang-tidy, rustfmt and clippy
cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings  # Rust checks at the root
```

`make build` accepts `TARGET=editor` (the default), `engine` and `cli`.

The editor draws its own interface with `voxel_gui`; a game draws no debug
interface of its own. The engine is instrumented for the Tracy profiler, but that instrumentation is compiled out unless configured on,
which `make profile` does. See
[docs/getting-started.md](docs/getting-started.md).

The first configure downloads pinned stb sources,
plus Tracy when profiling is enabled, and the first build lets Cargo fetch the
Rust crates `Cargo.lock` pins, wgpu and winit among them. The WGSL
shaders live in the `voxel_render` crate and are compiled by wgpu when the
renderer builds its pipelines.

## Tests

```sh
cargo test --workspace
cargo test -p voxel_editor
make build TARGET=engine
ctest --test-dir build/engine --output-on-failure
```

The tests are headless and need no window or graphics device. The editor can
also render itself offscreen for a look without a display:
`voxel_editor <project> --capture out.png --frames 6 --size 1600x900`.

## Build the engine independently

The engine is a standalone CMake project and does not require the game or root
workspace:

```sh
cmake -S cpp/engine -B build/engine -G Ninja -DCMAKE_BUILD_TYPE=Debug
cmake --build build/engine --target voxel_engine
```

The editor and the CLI are Cargo crates and need no CMake:

```sh
cargo build --release -p voxel_editor
cargo build -p voxel_cli
```

## Documentation

Guides:

| Page | Contents |
| --- | --- |
| [Getting started](docs/getting-started.md) | Requirements, build options, a minimal game |
| [Editor](docs/editor.md) | What the editor is, its layers, panels and dock, the toolkit boundary, and how a subsystem plugs into it |
| [Architecture](docs/architecture.md) | Engine layers, dependency direction, lifetime and error rules |
| [Rendering](docs/rendering.md) | The render passes, G-buffer, denoiser, GPU layouts, shaders |
| [Physics](docs/physics.md) | Fixed step, solver, broadphase, islands and sleeping |
| [Animation](docs/animation.md) | Clips, tracks, players, blending and animation events |
| [Particles](docs/particles.md) | Effects, emitters, emission timing, collision, sub emitters, lighting and volumetric smoke |
| [Audio](docs/audio.md) | Clips, voices, buses, spatialisation, zones and obstruction |
| [Authoring](docs/authoring.md) | Entities, components, scenes, prefabs, identity, behaviour lifecycle |
| [User interface](docs/ui.md) | The game's control tree, anchors, containers, themes, drawing and input routing |
| [Command line](docs/cli.md) | The `voxel` command: addressing, commands, output, exit codes, attached sessions |
| [Profiling](docs/profiling.md) | CPU and GPU zones, counters, captures, the Profiler panel and `voxel profile` |

API reference:

| Page | Types |
| --- | --- |
| [Engine](docs/api/engine.md) | `run`, `RunOptions`, `App`, `AppContext`, `FrameInfo` |
| [Desktop](docs/api/desktop.md) | `CursorShape`, `FileDrop`, `FileDialog`, `FileFilter`, `preference_directory`, `request_quit`, `raise_window`, `open_path`, `reveal_path` |
| [Process](docs/api/process.md) | `Process`, `ProcessConfig` |
| [Image](docs/api/image.md) | `Image`, `write_png`, `save_png` |
| [Profiler](docs/api/core/profiler.md) | `ProfileName`, `ProfileScope`, `profiling`, `profile_counter`, `profile_thread_name` |
| [Profile capture](docs/api/core/profile-capture.md) | `ProfileCapture`, `ProfileFrame`, `ProfileZone`, `ProfileCounter`, `ProfileTrack`, `ProfileCaptureReader`, `load_profile_capture`, `ProfileSummary`, `ProfileStatistic`, `ProfileCounterStatistic`, `ProfileDistribution`, `summarize_profile`, `profile_trace_json` |
| [Input](docs/api/input.md) | `InputMap`, `Input`, `Key`, `MouseButton` |
| [Window](docs/api/window.md) | `WindowConfig`, `WindowMode` |
| [Asset library](docs/api/asset-library.md) | `AssetLibrary` |
| [Project](docs/api/project.md) | `ProjectSettings`, `ProjectResult`, `create_project`, `build_project`, `BehaviorRequest`, `add_project_behavior` |
| [Project tree](docs/api/project-tree.md) | `ProjectTree`, `ProjectEntry`, `EntryKind`, `DocumentAssetKind`, `TreeChange`, `TreeChangeKind`, `create_document_asset`, `remove_project_entry` |
| [Scene](docs/api/scene/scene.md) | `Scene` |
| [Entity](docs/api/scene/entity.md) | `Entity`, `EntityConfig`, `EntityHandle`, `SceneRayCastHit`, `TransformStats` |
| [Scene change](docs/api/scene/scene-change.md) | `SceneChange`, `SceneChangeKind`, `SceneComponentKind`, `SceneComponentRef` |
| [Camera](docs/api/scene/camera.md) | `Camera`, `ProjectionMode`, `KeepAspect` |
| [Light](docs/api/scene/light.md) | `Light`, `DirectionalLight`, `PointLight`, `SpotLight`, `SkyMode` |
| [Environment](docs/api/scene/environment.md) | `Environment`, `BackgroundMode`, `SkyModel`, `AmbientSource`, `ExposureMode`, `AutoExposure`, `Clouds`, `Atmosphere`, `Tonemapper` |
| [Weather](docs/api/scene/weather.md) | `Weather`, `SurfaceWeather`, `Lightning` |
| [Animation](docs/api/scene/animation.md) | `AnimationPlayer`, `AnimationWorld`, `AnimationSample`, `AnimationTrigger`, `AnimationClipEntry` |
| [Animation clips](docs/api/scene/animation-clip.md) | `AnimationClipAsset`, `AnimationTrack`, `AnimationKey`, `AnimationTrackKind`, `AnimationInterpolation`, `AnimationLoopMode`, `AnimationRange`, `validate_animation_clip` and the file forms |
| [Scene animation](docs/api/scene/scene-animation.md) | `animation_clip_handle`, `validate_animation_document` |
| [World volume](docs/api/scene/world-volume.md) | `WorldVolume`, `WorldVolumeDims` |
| [Particles](docs/api/scene/particles.md) | `ParticleWorld`, `ParticleEmitter`, `Particle`, `ParticleCollider`, `ParticleContact`, `ParticleStats` |
| [Particle effects](docs/api/scene/particle-effect.md) | `ParticleEffectAsset`, `ParticleEmission`, `ParticleParameter`, `ParticleParameterId`, `ParticleCurve`, `ParticleGradient`, `ParticleColor`, `ParticleTurbulence`, `ParticleCollision`, `ParticleSubEmitter`, `ParticleDraw`, `validate_particle_effect` and the file forms |
| [Scene particles](docs/api/scene/scene-particles.md) | `particle_effect_handle`, `reload_particle_effect`, `validate_particles_document` |
| [Audio values](docs/api/audio/audio.md) | `AudioFrames`, `AudioBusId`, `audio_buses`, `AudioRolloff`, `AudioStreamPolicy`, `AudioPlaybackState`, `AudioPlaybackStatus`, `AudioAttenuation`, `AudioCone`, `AudioOneShot`, `AudioBusSettings`, `AudioMixBus`, `AudioReverb`, `AudioStats` |
| [Audio clips](docs/api/audio/audio-clip.md) | `AudioClip`, `AudioClipInfo`, `AudioFormat`, `decode_audio`, `load_audio_clip`, `read_audio_clip_info`, `resolved_stream_policy`, `make_audio_tone` |
| [Audio resources](docs/api/audio/audio-resource.md) | `AudioResourceAsset`, `AudioResourceEntry`, `AudioRange`, `AudioSelectionMode`, `AudioSelector`, `AudioSelection`, `validate_audio_resource` and the file forms |
| [Audio world](docs/api/audio/audio-world.md) | `AudioWorld`, `AudioWorldConfig`, `AudioBackendKind`, `AudioSource`, `AudioListener`, `AudioBus`, `AudioMix` |
| [Audio zones](docs/api/audio/audio-zone.md) | `AudioZone`, `AudioZoneSettings`, `AudioEnvironment`, `AudioObstructionSettings`, `AudioObstructionQuery`, `blend` |
| [Scene audio](docs/api/scene/scene-audio.md) | `audio_resource_handle`, `submit_scene_audio`, `resolve_audio_obstruction`, `validate_audio_document`, `SceneAudioStats` |
| [Material](docs/api/voxel/material.md) | `Material`, `MaterialId`, `MaterialType`, `MaterialBand` |
| [Voxel grid](docs/api/voxel/voxel-grid.md) | `VoxelGrid`, `GridDims`, `VoxelCoord`, `VoxelBox` |
| [Voxel body](docs/api/voxel/voxel-body.md) | `VoxelBodyConfig`, `VoxelBodyKind`, `DestructionSettings`, `DestructionStats` |
| [Vox model](docs/api/voxel/vox-model.md) | `VoxModel`, `VoxObject`, `VoxPlacement` |
| [Guid](docs/api/authoring/guid.md) | `Guid`, `GuidHash`, `generate_guid`, `to_string`, `guid_from_string` |
| [Property values](docs/api/authoring/property.md) | `PropertyType`, `PropertyValue`, `PropertyEntry`, `AssetReference`, `EntityReference` |
| [Component types](docs/api/authoring/component-type.md) | `ComponentTypeDescriptor`, `PropertyDescriptor`, `PropertyEnumOption`, `ComponentRegistry`, `ComponentSource`, `BehaviorFactory`, `component_keys` |
| [Component adapter](docs/api/authoring/component-adapter.md) | `ComponentAdapter`, `ComponentContext` |
| [Entity document](docs/api/authoring/entity-document.md) | `EntityDocument`, `EntityRecord`, `ComponentRecord`, `PrefabInstanceRecord`, `PropertyOverride`, `NodeRef`, `NodeKind`, `DocumentDiagnostic` |
| [Scene assets](docs/api/authoring/scene-asset.md) | `SceneAsset`, `PrefabAsset`, `UiAsset`, `SceneSettings`, `EnvironmentSettings` |
| [Asset metadata](docs/api/authoring/asset-meta.md) | `AssetMeta`, `AssetIndex`, `AssetIndexEntry` |
| [Document files](docs/api/authoring/document-file.md) | `load_scene`, `save_scene`, `load_prefab`, `save_prefab`, `load_ui`, `save_ui` and the text forms |
| [Game schema](docs/api/authoring/game-schema.md) | `GameSchema`, `export_game_schema`, `apply_game_schema`, `executable_identity` |
| [Scene realisation](docs/api/scene/scene-realization.md) | `Realization`, `RealizeConfig`, `RealizeInput`, `RealizedEntity`, `RealizedBehavior`, `attach_voxel_body`, `detach_voxel_body` |
| [Scene runtime](docs/api/scene/scene-runtime.md) | `SceneRuntime`, `SpawnRequest`, `SpawnToken`, `SpawnResult`, `SpawnState` |
| [Behavior](docs/api/scene/behavior.md) | `Behavior`, `BehaviorRegistrar` |
| [Engine events](docs/api/scene/engine-events.md) | `ContactEvent`, `ContactPhase`, `VoxelDestructionEvent` |
| [Rigid body](docs/api/physics/rigid-body.md) | `RigidBody` |
| [Static body](docs/api/physics/static-body.md) | `StaticBody` |
| [Box shape](docs/api/physics/box-shape.md) | `BoxShape`, `ShapeIndex` |
| [Shape cast](docs/api/physics/shape-cast.md) | `ShapeCastQuery`, `ShapeCastHit`, `ShapeOverlapQuery`, `ShapeOverlapContact` |
| [Physics material](docs/api/physics/physics-material.md) | `PhysicsMaterial` |
| [Physics world](docs/api/physics/physics-world.md) | `PhysicsWorld`, `PhysicsSettings`, `PhysicsStats`, `PhysicsContactEvent` |
| [Ray cast](docs/api/physics/ray-cast.md) | `RayCastQuery`, `RayCastHit` |
| [Ui](docs/api/ui/ui.md) | `Ui`, `Record`, `DrawStats`, `Event`, `EventKind` |
| [Node](docs/api/ui/ui-node.md) | `Node`, `Kind`, `LayoutPreset`, `SizeFlags`, `GrowDirection`, `MouseFilter`, `FocusMode`, `Side` |
| [Ui types](docs/api/ui/ui-types.md) | `Color4`, `TextureId`, `with_alpha`, `modulated` |
| [Theme](docs/api/ui/ui-theme.md) | `Theme`, `ThemeKey`, `StyleBox`, `StyleBoxKind`, `Margins`, `flat_style`, `empty_style`, `default_theme` |
| [Math](docs/api/core/math.md) | `Vec2`, `Vec3`, `Rect2`, `Color`, `Mat4`, `Basis`, `Quat`, `Transform`, `Pose`, `Aabb`, `ClipRange` |
| [Projection](docs/api/core/projection.md) | `Projection` |
| [Handle](docs/api/core/handle.md) | `Handle` and the public handle aliases |

`AGENTS.md` holds the rules for changing this repository.
