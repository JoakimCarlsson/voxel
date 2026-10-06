# Project

```rust
use voxel_project::{create_project, load_project, add_behavior, build_steps};
```

A game is not part of this repository. A game is a **project**: a directory
holding `project.voxel`, its assets, and its own Cargo project that depends on
the `voxel_engine` crate. The `voxel_project` crate is what creates one, reads
its settings, lists its build steps, and scaffolds Rust into it. The editor
opens projects; it never becomes one.

## Settings

| Type | Notes |
| --- | --- |
| `ProjectSettings` (`voxel_document`) | `name`, `game_executable`, `game_arguments`, `asset_root` (default `.`), `startup_scene`, `viewport_width` and `viewport_height` (default 1280 by 720, the resolution an interface is authored against). |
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
