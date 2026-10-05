# Project

```cpp
#include <voxel/project.hpp>
```

A game is not part of this repository. A game is a **project**: a directory
holding `project.voxel`, its assets, and its own CMake project that links the
standalone engine. This header is what creates one, reads its settings, builds
it, and scaffolds C++ into it. The editor opens projects; it never becomes one.

## Settings

| Type | Notes |
| --- | --- |
| `ProjectSettings` | `name`, `game_executable`, `game_arguments`, `asset_root` (default `.`), `startup_scene`, `viewport_width` and `viewport_height` (default 1280 by 720, the resolution an interface is authored against). |
| `ProjectResult` | `ok` and a `message` that is the reason on failure and the subject on success. |
| `ProjectOutput` | `std::function<void(std::string_view)>`, called with build output as it arrives. |

| Function | Notes |
| --- | --- |
| `std::filesystem::path project_settings_path(root)` | `<root>/project.voxel`. |
| `std::filesystem::path project_state_directory(root)` | `<root>/.voxel-editor`, which is not committed. |
| `std::filesystem::path project_state_path(root)` | `<root>/.voxel-editor/state.ini`. |
| `void ensure_project_state_directory(root)` | Creates it and its `.gitignore`. |
| `bool is_project(root)` | True when `project.voxel` exists. |
| `ProjectSettings load_project(root)` | Missing keys keep their defaults; unknown keys are ignored. |
| `bool save_project(root, const ProjectSettings&)` | |
| `std::filesystem::path project_binary(root, settings)` | Absolute path of the game executable, empty when unset. |
| `std::filesystem::path project_schema_path(root, settings)` | `voxel_schema.json` beside the binary. |

## Creating a project

| Function | Notes |
| --- | --- |
| `ProjectResult create_project(root)` | Writes `CMakeLists.txt`, `src/main.cpp`, `project.voxel`, `scenes/main.scene` and its sidecar, and `vox/`. Fails when the engine source path was not compiled in. |

The generated `CMakeLists.txt` globs `src/*.cpp` with `CONFIGURE_DEPENDS`
rather than listing sources. Adding a behaviour is then writing a file, and
nothing ever has to rewrite the project's build script. This is the opposite of
the rule for this repository's own sources, deliberately: a generated project
belongs to its author.

## Behaviours

A scaffolded behaviour registers itself through
[`BehaviorRegistrar`](scene/behavior.md), so adding one changes no other file:
no header to include, no `register_*` call to add to `main.cpp`. The editor's
build step re-exports the [game schema](authoring/game-schema.md), which is how
the new component reaches the inspector.

| Type | Notes |
| --- | --- |
| `BehaviorRequest` | `name` as a person typed it, `type_key`, the `directory` to write into (default `src`), and the `recipes` to compose. |
| `BehaviorRecipe` | A recipe's `key` and the one-line `summary` that says what it gives you. |
| `BehaviorScaffold` | `ok`, `message` (the project-relative path on success, the reason on failure), and the `source` written. |

| Function | Notes |
| --- | --- |
| `std::string behavior_class_name(std::string_view name)` | `Door Opener` and `DoorOpener` both give `DoorOpener`. |
| `std::string behavior_file_stem(std::string_view name)` | `door_opener`. |
| `std::string behavior_type_key(std::string_view name)` | `game.door_opener`. |
| `std::vector<BehaviorRecipe> behavior_recipes()` | Every recipe the engine ships, by key. |
| `std::string behavior_source(const BehaviorRequest&)` | The file's text, without writing it. |
| `BehaviorScaffold add_project_behavior(root, const BehaviorRequest&)` | Writes the source and, for a project whose build script lists sources explicitly, adds it to that list. Refuses to overwrite. |

## Building

| Type | Notes |
| --- | --- |
| `ProjectBuildStep` | A `ProcessConfig`, a `description` for progress, and a `failure_message`. |

| Function | Notes |
| --- | --- |
| `std::vector<ProjectBuildStep> project_build_steps(root, settings)` | Configure, compile, then export the schema. The third step is omitted when the project has no executable. |
| `ProjectResult build_project(root, const ProjectOutput&)` | Runs the steps in order, stopping at the first failure. |

Exporting the schema is a build step rather than an afterthought because a
binary and a schema that disagree are the one state the editor must be able to
detect. See [Game schema](authoring/game-schema.md).

## Example

```cpp
voxel::BehaviorRequest request;
request.name = "Door Opener";
request.type_key = voxel::behavior_type_key(request.name);

const voxel::BehaviorScaffold scaffold =
    voxel::add_project_behavior(root, request);
if (scaffold.ok) {
    static_cast<void>(voxel::open_path(scaffold.source));
    static_cast<void>(voxel::build_project(root, output));
}
```

See also: [Project tree](project-tree.md), [Behavior](scene/behavior.md),
[Game schema](authoring/game-schema.md), [Process](process.md),
[Authoring model](../authoring.md).

## Recipes

`BehaviorRequest::recipes` names capabilities to scaffold over. Each is a file
under `cpp/engine/templates/recipes` divided into sections — `summary`, `includes`,
`properties`, `apply_property`, `fields`, `helpers`, `members`, `initialize`,
`update`, `fixed_update` — and `behavior_source` merges the sections of every
named recipe into the one behaviour: includes are unioned and sorted, the
property descriptors are concatenated, and a hook is only written when some
recipe filled it.

What comes out is working code, not a stub with holes in it. That is the point:
it is how someone writing a behaviour learns which engine calls do the job,
without reading the engine. Adding a recipe is adding a file; nothing else
knows their names.
