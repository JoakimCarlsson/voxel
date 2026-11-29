# Project

```rust
use voxel_project::{create_project, load_project, add_behavior, build_steps, publish_project};
```

A game is not part of this repository. A game is a **project**: a directory
holding `project.voxel`, its assets, and its own Cargo project that depends on
the `voxel_engine` crate. The `voxel_project` crate is what creates one, reads
its settings, lists its build steps, and scaffolds Rust into it. The editor
opens projects; it never becomes one.

## Settings

| Type | Notes |
| --- | --- |
| `ProjectSettings` (`voxel_document`) | `name`, `version` (default `0.1.0`), `game_executable`, `game_arguments`, `asset_root` (default `.`), `startup_scene`, `publish_scenes` and `publish_include` (comma separated lists, see [Publishing](#publishing)), `viewport_width` and `viewport_height` (default 1280 by 720, the resolution an interface is authored against). |
| `Outcome` | `ok` and a `message` that is the reason on failure and the subject on success. `Outcome::success(message)` and `Outcome::failure(message)` build one. |

| Function | Notes |
| --- | --- |
| `load_project(root: &Path) -> ProjectSettings` | Reads `<root>/project.voxel`. Missing keys keep their defaults; unknown keys are ignored; the name defaults to the directory name. |
| `save_project(root: &Path, settings: &ProjectSettings) -> bool` | |
| `project_binary(root, settings) -> PathBuf` | Absolute path of the game executable, empty when unset. |
| `project_schema_path(root, settings) -> PathBuf` | `voxel_schema.json` beside the binary. |
| `ensure_state_directory(root)` | Creates `<root>/.voxel-editor`, which is not committed, and its `.gitignore`. |

## Creating a project

| Function | Notes |
| --- | --- |
| `create_project(root: &Path, engine_dir: &Path) -> Outcome` | Writes `Cargo.toml` depending on the `voxel_engine` crate at `engine_dir`, `src/main.rs`, `src/behaviors/mod.rs`, `.gitignore`, `project.voxel`, `scenes/main.scene` and its sidecar, and `vox/`. Fails when the engine path is empty. |

The generated manifest has its own empty `[workspace]` table, so a project
inside another Cargo workspace still builds on its own. The package name is the
directory name lowercased with anything but letters and digits replaced by `_`,
and `project.voxel` names `target/release/<package>` as the game executable. The
templates live in `crates/voxel_project/templates` and are embedded in the
crate. The generated `main` registers the game's behaviours in a
`ComponentRegistry`, answers `--voxel-export-schema` through
`export_schema_if_requested`, and otherwise calls `run`.

## Behaviours

A scaffolded behaviour is a module in `src/behaviors` with a `register`
function; `add_behavior` rewrites `src/behaviors/mod.rs` from the modules in
that directory, in name order, so the new one is declared and registered. The
editor's build step re-exports the [game schema](authoring/game-schema.md),
which is how the new component reaches the inspector.

| Type | Notes |
| --- | --- |
| `BehaviorRequest` | `name` as a person typed it, `type_key` (empty derives it from the name), and the `recipes` to compose. |
| `BehaviorRecipe` | A recipe's `key` and the one-line `summary` that says what it gives you. |
| `BehaviorScaffold` | `ok`, `message` (the project-relative path on success, the reason on failure), and the absolute `source` path written. |

| Function | Notes |
| --- | --- |
| `class_name(name: &str) -> String` | `Door Opener` and `DoorOpener` both give `DoorOpener`. |
| `file_stem(name: &str) -> String` | `door_opener`. |
| `type_key(name: &str) -> String` | `game.door_opener`. |
| `recipes() -> Vec<BehaviorRecipe>` | Every recipe the project crate ships, by key. |
| `behavior_source(&BehaviorRequest) -> String` | The file's text, without writing it (`voxel_project::source`, re-exported under this name). |
| `add_behavior(root: &Path, &BehaviorRequest) -> BehaviorScaffold` | Writes the source into `src/behaviors` and regenerates `src/behaviors/mod.rs`. Refuses to overwrite. |

## Building

`BuildStep` holds an `executable`, its `arguments`, a `working_directory`, a
`description` for progress, and a `failure_message`. `build_steps(root,
&settings)` returns the steps: `cargo build --release`, then the built binary
run with `--voxel-export-schema <schema path>`. The second step is omitted when
the project has no executable. The crate only describes the steps; the editor
and `voxel build` run them in order, stopping at the first failure.

Exporting the schema is a build step rather than an afterthought because a
binary and a schema that disagree are the one state the editor must be able to
detect. See [Game schema](authoring/game-schema.md).

## Publishing

`publish_project(root, &settings, destination, debug) -> Result<Published, String>`
writes a built game into a directory that runs on its own, from any working
directory and without arguments:

```text
<destination>/<name>            the game executable, named after the project
<destination>/project.voxel     asset_root = assets.pak, the startup scene, the name, the version
<destination>/assets.pak        the assets the game uses, in one file
```

The engine looks for a `project.voxel` beside the running executable; when one
is there, `run` mounts the asset pack it names and starts in its startup scene
(see [`RunOptions`](engine.md#runoptions)). Zip the directory to ship it. The
executable is the build of the platform it was built on, so publish on each
platform the game ships for. Its file name is the project's `name` with what a
file name cannot hold replaced by `_`, and the built binary's extension.

`published_files(asset_root, &settings) -> PublishContent` chooses what is
packed, as `files` and the `warnings` for what was asked for or referred to
but is not in the project:

- the scenes of `publish_scenes`, or every scene when it is empty, and the
  startup scene;
- everything those refer to through any chain of asset references: prefabs,
  models, interfaces, audio resources and their clips, animation clips,
  particle effects;
- the files and folders of `publish_include`, for assets a game only loads by
  path in code;
- the `.meta` sidecar of each.

An asset nothing refers to is left out. Hidden directories and the ones the
project tree ignores are never searched, a file that is not an asset kind is
not packed, and `game_arguments` are not applied to a published game.

The pack (`voxel_document::write_pack`, `mount_pack`) is a header, an index and
the files end to end, uncompressed, so an asset is read or streamed straight
from its byte range. Once mounted, the pack file stands for the asset root
directory: `voxel_document::read_file`, `locate_file` and `file_exists`, which
the asset library, the scene loader and audio streaming read through, answer
for a path below it from the pack. A pack of another format version is refused
with a message naming the version found and the one required.

`publish_steps(root, &settings, debug)` are the steps that build what is
shipped: `build_steps` for a release, and for a debug publish one
`cargo build` without `--release`, which leaves the exported schema alone. A
debug publish takes the binary from the `debug` directory beside the
`release` directory `game_executable` names, and fails when the path has none.

Publishing again into the same directory replaces the earlier publish,
removing the old executable when the name changed. A destination that holds
the project, that lies among its assets other than below a hidden directory,
or that holds anything but an earlier publish is refused, and so is a project
whose `game_executable` is unset or not built. `Published` reports the
`destination`, the `executable`, the `files` packed, the `bytes` written and
the `warnings`. `voxel project publish <directory>` and the editor's
**Project, Publish Game...** run the build steps and then this.

A project made by `create_project` hides the console window of its release
build on Windows, through `windows_subsystem = "windows"` at the top of its
`src/main.rs`; add the same line to an older project. The executable carries
no icon.

## Example

```rust
use voxel_engine::desktop::{Process, ProcessConfig};

let request = BehaviorRequest {
    name: "Door Opener".to_owned(),
    type_key: String::new(),
    recipes: vec!["audio".to_owned()],
};
let scaffold = add_behavior(&root, &request);
if scaffold.ok {
    for step in build_steps(&root, &load_project(&root)) {
        let process = Process::spawn(&ProcessConfig {
            executable: step.executable.into(),
            arguments: step.arguments,
            working_directory: step.working_directory,
        })?;
        report(process);
    }
}
```

See also: [Project tree](project-tree.md), [Behavior](scene/behavior.md),
[Game schema](authoring/game-schema.md), [Process](process.md),
[Authoring model](../authoring.md).

## Recipes

`BehaviorRequest::recipes` names capabilities to scaffold over. Each is a file
under `crates/voxel_project/templates/recipes` divided into sections —
`summary`, `imports`, `properties`, `apply_property`, `fields`, `defaults`,
`helpers`, `members`, `initialize`, `update`, `fixed_update` — and
`behavior_source` merges the sections of every named recipe into the one
behaviour: imports are unioned and sorted, the property schemas are
concatenated, and a hook is only written when some recipe filled it.

What comes out is working code, not a stub with holes in it. That is the point:
it is how someone writing a behaviour learns which engine calls do the job,
without reading the engine. Adding a recipe is adding a file; nothing else
knows their names.
