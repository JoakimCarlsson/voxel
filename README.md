# Voxel

A C++23 voxel game engine: an SDL3 window backed by a Vulkan swapchain that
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

The repository is the tool. `engine/` is the library a game links: the runtime
and the authored data model it loads, entities, components, scenes and prefabs
included. `authoring/` is the editing layer over it, undo history and the
session protocol, which no game links. `editor/` and `cli/` are the two
programs built on both: the one a person drives and the one an agent drives.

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
- clang-format, clang-tidy and run-clang-tidy
- GNU Make
- A Vulkan 1.3 driver and `dxc`: the Vulkan SDK, which ships `dxc` on Windows,
  Linux and macOS. On macOS the engine runs on MoltenVK through the Vulkan
  portability extensions. The exact packages are in
  [docs/getting-started.md](docs/getting-started.md).

## Run

```sh
make run    # Build and start the editor
make debug  # Build and start a debug editor
make build  # Build the editor without running it
make build TARGET=engine # Build only the standalone engine
make build TARGET=cli # Build the command-line front end
make build TARGET=benchmark # Build the benchmark tool
make env    # Build the CLI and put it on the PATH
make benchmark # Build and open the benchmark launcher
make profile # Build and run with Tracy instrumentation
make fmt    # Format first-party C++
make lint   # Check formatting and run clang-tidy
```

`make build` accepts `TARGET=editor` (the default), `engine`, `authoring`, `cli` and `benchmark`.

The window hosts a Dear ImGui context for the editor; a game draws no Dear
ImGui of its own. The engine is instrumented for the Tracy profiler, but that instrumentation is compiled out unless configured on,
which `make profile` does. See
[docs/getting-started.md](docs/getting-started.md).

The first configure downloads pinned SDL3, Vulkan-Hpp, VMA, and Dear ImGui
sources, plus Tracy when profiling is enabled. HLSL shaders under
`engine/shaders` are compiled to SPIR-V by `dxc` during the build and embedded
into the engine.

## Tests

```sh
make build
ctest --test-dir build/editor --output-on-failure
make build TARGET=cli
ctest --test-dir build/cli --output-on-failure
```

The tests are headless and need no window or graphics device.

## Build the engine independently

The engine is a standalone CMake project and does not require the game or root
workspace:

```sh
cmake -S engine -B build/engine -G Ninja -DCMAKE_BUILD_TYPE=Debug
cmake --build build/engine --target voxel_engine
```

The editor is standalone in the same way, and pulls in the engine itself:

```sh
cmake -S editor -B build/editor -G Ninja -DCMAKE_BUILD_TYPE=Debug
cmake --build build/editor --target voxel_editor
```

## Documentation

Guides:

| Page | Contents |
| --- | --- |
| [Getting started](docs/getting-started.md) | Requirements, build options, a minimal game |
| [Editor](docs/editor.md) | What the editor is, its layers, and how a subsystem plugs into it |
| [Architecture](docs/architecture.md) | Engine layers, dependency direction, lifetime and error rules |
| [Rendering](docs/rendering.md) | The render passes, G-buffer, denoiser, GPU layouts, shaders |
| [Physics](docs/physics.md) | Fixed step, solver, broadphase, islands and sleeping |
| [Animation](docs/animation.md) | Clips, tracks, players, blending and animation events |
| [Particles](docs/particles.md) | Effects, emitters, emission timing, collision, sub emitters, lighting and volumetric smoke |
| [Audio](docs/audio.md) | Clips, voices, buses, spatialisation, zones and obstruction |
| [Authoring](docs/authoring.md) | Entities, components, scenes, prefabs, identity, behaviour lifecycle |
| [User interface](docs/ui.md) | The control tree, anchors, containers, themes, drawing and input routing |
| [Command line](docs/cli.md) | The `voxel` command: addressing, commands, output, exit codes, attached sessions |
| [Benchmark](docs/benchmark.md) | The `voxel_benchmark` tool: load ramps for physics, destruction and rendering, scores and reports |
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
| [Scene debug](docs/api/scene/scene-debug.md) | `CrateSpawn`, `spawn_debug_crates`, `spawn_debug_crate_pyramid`, `destroy_debug_crate` |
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
| [Ui](docs/api/ui/ui.md) | `Ui`, `Event`, `EventKind` |
| [Control](docs/api/ui/ui-control.md) | `Control`, `LayoutPreset`, `SizeFlags`, `GrowDirection`, `MouseFilter`, `FocusMode`, `Side` |
| [Canvas](docs/api/ui/ui-canvas.md) | `Canvas`, `NullCanvas`, `Color4`, `TextureId`, `Stroke`, `Segment`, `FontMetrics` |
| [Theme](docs/api/ui/ui-theme.md) | `Theme`, `ThemeKey`, `StyleBox`, `StyleBoxKind`, `Margins`, `flat_style`, `empty_style`, `default_theme` |
| [Containers](docs/api/ui/ui-container.md) | `Container`, `BoxContainer`, `VBoxContainer`, `HBoxContainer`, `MarginContainer`, `CenterContainer`, `PanelContainer`, `GridContainer`, `GridMetrics` |
| [Widgets](docs/api/ui/ui-widgets.md) | `Panel`, `Label`, `TextureRect`, `HorizontalAlignment`, `VerticalAlignment`, `StretchMode` |
| [Ranges](docs/api/ui/ui-range.md) | `Range`, `ProgressBar`, `Slider`, `ScrollBar`, `FillMode` |
| [Buttons](docs/api/ui/ui-button.md) | `BaseButton`, `Button`, `CheckBox`, `ButtonState` |
| [Line edit](docs/api/ui/ui-line-edit.md) | `LineEdit` |
| [Scroll container](docs/api/ui/ui-scroll-container.md) | `ScrollContainer` |
| [Tab container](docs/api/ui/ui-tab-container.md) | `TabContainer` |
| [Popups](docs/api/ui/ui-popup.md) | `Popup`, `PopupMenu`, `PopupItem` |
| [Math](docs/api/core/math.md) | `Vec2`, `Vec3`, `Rect2`, `Color`, `Mat4`, `Basis`, `Quat`, `Transform`, `Pose`, `Aabb`, `ClipRange` |
| [Projection](docs/api/core/projection.md) | `Projection` |
| [Handle](docs/api/core/handle.md) | `Handle` and the public handle aliases |

`AGENTS.md` holds the rules for changing this repository.
