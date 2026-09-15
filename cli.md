# CLI

`engine/` is the library, `editor/` is the program a human drives, and `cli/`
is the program an agent drives. All three are standalone CMake projects over
the same public engine API, and all three write the same files. The CLI is not
a scripting bridge bolted onto the editor and not a second authoring model: it
is a third front end onto the document and command layers the editor already
uses, so an agent and a human editing the same project are running the same
code against the same data.

The binary is `voxel`.

```sh
voxel scene tree Levels/arena.scene
voxel entity create --parent 3f2a... --type voxel.point_light --name "Key light"
voxel component set 91c4... voxel.point_light.range=6.0
voxel project build
```

## Why

An agent working on a voxel project today has two bad options. It can edit
`.scene` JSON by hand, which means reinventing the component registry's
validation, the prefab override rules and the identity guarantees, and getting
them subtly wrong in ways that surface as a corrupt document three commits
later. Or it can drive the editor's user interface, which is not addressable,
not scriptable and not something two parties can share.

The CLI closes that gap. Every mutation goes through the same `Command` objects
the editor's menus issue, validated against the same `ComponentRegistry`,
written by the same `save_scene` and `save_prefab`. An agent cannot express an
edit the editor could not have made, and cannot produce a file the editor
cannot open.

The second half is the shared session. A human with the editor open and an
agent with a terminal are working on one project; the CLI can attach to that
running editor so the agent's edits land in the human's viewport immediately
and in the human's undo stack, where they can be inspected and reverted like
any other change. That is the difference between an agent that works alongside
a person and one that fights them over a file on disk.

## Headless entry points leave the engine

The engine currently carries command-line handling that does not belong to a
library:

| Removed from `engine/include/voxel/engine.hpp` | Replacement |
| --- | --- |
| `run_tooling(int argc, char** argv)` | The CLI owns all command-line surface. |
| `ToolingRequest` | Gone with it. |
| `parse_run_options(int argc, char** argv)` | The project template's `main` builds `RunOptions` itself; the CLI builds them when it launches a game. |

After this the engine parses no arguments, claims no flag names and decides no
process exit codes on its own. `run(App&, const RunOptions&)` stays: it takes a
struct, not an `argv`. A library should be told what to do, not go looking for
it in the command line of whatever program linked it.

One constraint does not move, and pretending otherwise would produce a broken
design. A project's own component types are compiled C++ inside the game
executable; only that process has them registered. The schema export therefore
has to run in the game's process, and no CLI can do it from outside without
loading game code, which the editor is forbidden to do and the CLI should not
do either. What changes is that this stops being an engine entry point and
becomes a few explicit lines in the project template's `main`, calling the
public `export_game_schema` and `save_game_schema` from
[`game_schema.hpp`](docs/api/authoring/game-schema.md):

```cpp
int main(int argc, char** argv) {
    if (schema_export_requested(argc, argv)) {
        save_game_schema(export_game_schema(component_registry(), build_id),
                         schema_path(argc, argv));
        return 0;
    }
    ...
}
```

`export_game_schema` is a library function and stays public. The flag name, the
path convention and the decision to exit are the CLI's and the template's, and
`voxel project init` writes that `main` for the project. The CLI invokes it
through `voxel schema export`, and the editor keeps doing what it does now,
one layer up.

## Structure

```text
cli/
  src/
    main.cpp
    command/        command table, parsing, dispatch, help
    output/         human, json, ndjson and tsv writers, exit codes
    session/        discovery of and attachment to a running editor
    ops/            one file per noun: project, scene, prefab, entity, component, asset, schema
  tests/            headless CLI tests (voxel_cli_tests, CTest)
  CMakeLists.txt    Standalone project for voxel_cli_lib and voxel
```

`voxel_cli_lib` holds everything and `voxel` is a `main` over it, so the tests
exercise the real command table rather than shelling out. List sources
explicitly; they are not globbed. Configuring `cli/` alone pulls the engine in
as a subdirectory, the same way `editor/` does.

```sh
make build TARGET=cli
ctest --test-dir build/cli --output-on-failure
```

### Getting it on PATH

The CLI is built in this repository and run in someone else's project, so it
has to be reachable from there. `make env` builds it and puts `build/cli` on
the PATH, idempotently, and is safe to re-run after every rebuild because the
binary stays in place.

On Unix it appends to `~/.profile`, `~/.bashrc` and `~/.zshrc`, each guarded by
a `# voxel-env:<dir>` marker it greps for first, so a second run reports the
entry instead of duplicating it. On Windows it prepends the directory to the
user `Path` through `[Environment]::SetEnvironmentVariable`, after checking it
is not already there.

Both branches then warn if another `voxel` is earlier on the PATH and would
shadow this build, and say to open a new terminal, because neither a shell that
has already sourced its rc files nor an already-running `cmd` picks the change
up.

A stale `build/cli` with a `voxel.exe` and a `voxel_cli_lib` in it is already
on disk from an earlier attempt whose sources are not in git. Delete it before
starting; it will otherwise configure against a `cli/` that does not exist.

## Layers

```text
cli             argument parsing, output shape, exit codes
   |
ops             one operation per verb, no formatting, returns values
   |
authoring       document, command, history, selection, document editing
   |
public engine API
```

`ops/` never prints and never calls `exit`. It returns values and diagnostics,
`output/` renders them in the requested format and `main.cpp` maps the result
to an exit code. That split is not ceremony: it is what lets the tests call
operations directly instead of scraping stdout, and it is what the attached
session forwards, since a command sent to a running editor has to come back as
a result the caller renders, not as text the editor already printed.

### The authoring layer has to be shared

The document and command layers live in `editor/src/document/` today. The CLI
needs them, and none of the three obvious ways of getting at them is free:

- Linking `voxel_editor_lib` drags Dear ImGui, SDL and the panel registry into
  a terminal program, and points `cli -> editor`, a dependency the repository
  does not otherwise have.
- Re-implementing edits on `EntityDocument` in the CLI duplicates the exact
  logic the rules say must have one home, and guarantees the two drift.
- Promoting `document/` and `preview/` into a headless authoring library that
  both `editor/` and `cli/` link keeps one implementation and one dependency
  direction.

The third is the only one that survives the rules, and it is a small move:
those two folders are already headless and already tested without a window,
which is why `editor/tests/` can run them today. It is still a real
architectural change and should land as its own commit, before any CLI
command exists.

Undo is the reason this matters beyond tidiness. A detached CLI invocation is
one process and could skip history entirely, but an attached one cannot: an
agent's edit has to arrive in the human's undo stack as one entry they can
inspect and revert. That only works if both front ends apply the same
`Command` objects to the same `Document`.

## Everything comes from the registry

The repository already refuses per-component-type switches in shared document,
viewport and realization code. The CLI holds to the same rule, and gets more
out of it than any of them.

`ComponentTypeDescriptor` and `PropertyDescriptor` already carry the key,
label, category, property types, defaults, enum options, ranges, multiplicity
and the required and conflicting type lists. That is a complete command
specification. The CLI does not hard-code a single component:

- `voxel component add <entity> voxel.point_light` resolves the key through
  `ComponentRegistry::find`, and pulls in prerequisites as one undo entry
  exactly as `added_component` already does.
- `voxel component set <entity> voxel.point_light.range=6.0` validates the
  value against that property's `PropertyType`, `minimum`, `maximum` and
  `options` before building a command, and reports the descriptor's own label
  and bounds when it fails.
- `voxel component types --format json` emits the registry, which is how an
  agent discovers what it may write without a human writing documentation
  for it.

The consequence is that a project's own behaviours are addressable by the CLI
with no CLI change at all. `voxel schema export` runs the game binary, the
schema comes back as `ComponentSource::Game` descriptors, `apply_game_schema`
merges them, and the game's `enemy.patrol` component is now settable by name
with its ranges enforced. A CLI that knew about lights specifically could
never do that.

Which means the CLI loads that schema at startup, the way the editor does:
built-in types first, then the project's exported schema beside its binary if
one is there. A stale schema is refused rather than used, with the same check
that blocks Play — a document referring to a component type the loaded registry
does not have keeps that data across a save and reports it, never silently
drops it. An agent editing game components on a stale schema would be writing
against a contract that no longer exists.

## Commands

`voxel` runs inside the project it edits. It walks up from the working
directory until it finds a `project.voxel`, the way git finds `.git`, so it
works from the project root or any directory under it, and two projects in two
shells never see each other. `VOXEL_PROJECT` overrides the walk for scripts
that cannot change directory. There is no project flag: `cd` is the flag.

The launched game resolves its project the same way, from the working
directory it is started in, so `voxel run` and the editor both set that
directory and neither passes a project path.

Nouns match the repository's nouns.

### Addressing

An entity `Guid` names a node inside a document but not which document, so it
is not an address on its own. Unity solves this with `GlobalObjectId`, one
token carrying the asset's GUID, the object's local id within it and the
prefab instance it belongs to. The same three parts apply here, spelled to be
typed:

```text
Levels/arena.scene#3f2a1c...          entity 3f2a1c in that scene
8d41...#3f2a1c...                     the same, by the document's asset Guid
Levels/arena.scene#3f2a1c...@9b02...  that entity inside prefab instance 9b02
```

The document is a project-relative path or the asset `Guid` from its `.meta`.
Paths are what a human types and what `scene tree` prints; the asset `Guid` is
what survives the file being moved, and both resolve through the asset index.
The instance suffix is what `instance override` addresses, and is the only
place the third part is needed.

Every mutating command prints the address of what it created or changed, so
`entity create` returns the new entity's address and `component add` the
component's. An agent that cannot name what it just made cannot make anything
else.

| Command | Does |
| --- | --- |
| `voxel project init\|info` | Create a project, or report settings, asset root, startup scene and game executable. |
| `voxel project build` | Run `project_build_steps` and stream progress. |
| `voxel scene new\|tree\|show\|validate` | Create a scene, print its hierarchy, print one node, or report document diagnostics. |
| `voxel scene settings` | Read and write environment, destruction and starting camera. |
| `voxel prefab new\|apply\|unpack` | Prefab authoring and instance reconciliation. |
| `voxel entity create\|delete\|rename\|reparent\|reorder\|show` | Entity structure, one undo entry each. |
| `voxel entity transform` | Read and write local transforms. |
| `voxel component add\|remove\|set\|reset\|list\|types` | Component edits and registry introspection. |
| `voxel instance override\|revert` | Prefab instance property overrides. |
| `voxel asset list\|find\|show\|reimport` | The asset library and `.meta` identity. |
| `voxel asset move\|remove\|folder` | Move, delete and create, carrying the `.meta` and journalling the move. |
| `voxel validate` | The whole project: duplicate identities, missing or orphaned `.meta`, unresolvable references, overrides with no target. |
| `voxel behavior new` | `add_project_behavior`, the CLI face of the editor's Create menu. |
| `voxel schema export\|show\|diff` | Game schema, and whether it matches the built executable. |
| `voxel open` | Launch the editor on this project, or focus the one already on it. |
| `voxel run` | Launch the game as a separate process with `--scene`, stream its output. |
| `voxel test` | Run the project's tests, filtered by `--filter`, `--category` and `--suite`. |
| `voxel diff\|status\|conflicts` | Document-aware comparison against a revision, the working tree, or a merge. |
| `voxel session list\|attach\|status` | Find and talk to a running editor. |
| `voxel undo\|redo\|history` | Attached only: the shared undo stack. |
| `voxel help` | The command table, its arguments and their types. |
| `voxel doctor\|env\|version` | Diagnostics. |

`--dry-run` is accepted by every mutating command and prints the commands that
would be applied without applying them. Unity pairs `MoveAsset` with a
`ValidateMoveAsset` that answers whether the move is legal before anything
happens; `--dry-run` is that, generalized to every verb.

### One writer at a time, and batching

Unity takes a `Temp/UnityLockfile` for the whole session and a second Editor
refuses to open the project at all. The lesson worth taking is the lock; the
lesson worth refusing is its lifetime, because Unity's most common failure is
a stale lockfile left by a process that died, and a lock held for a whole
session is a lock that will be stale eventually.

A mutating command takes an exclusive lock on the project for the milliseconds
it holds a document open, writes its own process id into it, and releases it on
exit. A lock whose process is gone is stale and is taken over, not reported.
Without this, two `component set` commands run in parallel both load, both
apply and both save, and one edit disappears with no error anywhere.

Read-only commands take no lock.

Ten edits should also not be ten load-parse-save cycles. Unity pauses its asset
database between `StartAssetEditing` and `StopAssetEditing` so a group of
changes is processed once rather than one at a time; the same shape applies
here. `voxel apply <file>` reads a list of commands, opens each document once,
applies them in order under one lock, and saves once, as one undo entry. A
failure anywhere applies nothing, because a half-applied batch is worse than a
rejected one.

Assets are never moved, renamed or deleted with the filesystem. A `.vox` and
its `.meta` carry one identity between them, and separating them breaks every
reference in the project, so `asset move` and `asset remove` move both and
write the journal entry in `.voxel-editor/` that the editor already keeps.
This is the one place the CLI has to be used instead of `mv`, and `validate`
is what catches it when someone did not.

### Diffing documents

A line diff of a `.scene` is close to useless: the file is JSON, records move
when the hierarchy does, and the interesting change is buried in it. `voxel
diff` compares two documents as documents. It loads both, walks them by `Guid`
and reports entities added, removed, reparented and renamed, and component
properties changed, naming each property by its descriptor's label and
printing the before and after values. Prefab instances report override
changes rather than the expanded hierarchy. `--format json` makes the same
result machine-readable, which is what lets an agent check what it just did.

`voxel status` is that diff against the working tree, and pairs every asset
with its `.meta` so a model staged without its sidecar is reported rather than
committed. `voxel conflicts` lists documents a merge left unresolved and
diffs each side against the base.

### Discovery

`voxel help` prints the command table, and `voxel help <command>` one command's
arguments with their types, defaults and accepted values. Under `--format
json` it emits the whole table as data. Together with `voxel component types`,
which does the same for the registry, that is the entire surface an agent
needs to read before it writes anything, and neither is hand-maintained: both
are generated from the structures that already define them.

## Detached and attached

**Detached** is the default. No editor is running; the CLI opens the documents
it needs, applies commands, saves through `save_scene` and `save_prefab` with
the project's `.voxel-editor/` backup directory, and exits. It honours
`changed_on_disk` and refuses a save whose file moved underneath it, the same
refusal the editor makes. This mode is deterministic, needs no window and is
what runs in CI.

**Attached** is the interesting one. The editor advertises a local endpoint for
the project it has open; `voxel session list` finds it and any command run with
`--attach` is forwarded there instead of touching files. The editor applies it
through `Document::apply` on the main thread at a defined point in its frame,
which means:

- the change is visible in the human's viewport on the next frame, because the
  preview scene is rebuilt from the document the same way it is for a menu
  edit;
- it is one entry in the human's undo history, labelled, and `Ctrl+Z` reverts
  it;
- the document is marked dirty and the human decides when to save;
- nothing races the frame loop, because the command is drained where the
  editor already drains `ActionQueue`.

An agent can therefore propose work into a live session and the human keeps
the veto. The editor must be able to refuse attachment and must show that a
session is attached; an agent silently editing a project someone has open is
the failure mode this whole design exists to avoid.

The transport is a local socket carrying one request and one response per
command, framed as JSON. It is not a shell, it evaluates nothing, and it
exposes exactly the command table and nothing more. No arbitrary code
execution into the editor process, in either direction.

## Output and exit codes

`--format human|json|ndjson|tsv`, defaulting to `human` on a terminal and
`tsv` when piped. `--format json` is the contract for agents: every command
that prints anything has a documented object shape. Progress-carrying commands
such as `project build` support `ndjson`, streaming events and ending with one
result object. Errors go to stderr; results go to stdout. Nothing parses
progress text.

A failure is as structured as a success. Under `--format json` an error is an
object on stderr carrying the exit code, a stable machine-readable `error` key,
the message, and the address and property it is about when it has one:

```json
{"code": 5, "error": "property_out_of_range", "message": "range is 0 to 50",
 "address": "Levels/arena.scene#3f2a1c", "property": "voxel.point_light.range"}
```

An agent that can parse success and not failure cannot correct itself, which
is most of what an agent does.

| Code | Meaning |
| --- | --- |
| 0 | Success |
| 1 | General error |
| 2 | Usage error |
| 3 | No project, or the path is not a project |
| 4 | Document rejected: version mismatch, or a diagnostic the file must be repaired for |
| 5 | Validation failed: unknown component key, property out of range, missing prerequisite |
| 6 | Operation failed: build, save, launch |
| 7 | No running editor to attach to, or it refused |
| 8 | Tests ran and failed |
| 9 | The project is locked by another `voxel` that is still alive |
| 130 | Interrupted |
| 143 | Terminated |

Code 8 is separate from 6 on purpose: a failed test run is a result, not an
error, and an agent must not retry it. 130 and 143 are separate from both
because `run` streams a game until it exits and `project build` can run long,
and an agent has to tell being killed apart from failing.

Environment: `VOXEL_PROJECT`, `VOXEL_FORMAT`, `VOXEL_SESSION`,
`VOXEL_NO_COLOR`.

## Rules

- `cli -> authoring -> public engine API`. The CLI never reaches into engine
  internals and never links the editor.
- No per-component-type code anywhere in `cli/`. If a command needs to know
  what a light is, the registry is missing something.
- The CLI writes nothing into a project's source tree that the editor would
  not. Its own state, if it ever needs any, goes where the editor's goes.
- No new file formats, no export step, no CLI-only fields. If the CLI can
  write it, the editor can open it, and the reverse.
- `ops/` returns values; only `output/` prints and only `main.cpp` exits.
- Tests are headless and cover `ops/` directly, including the failure paths,
  because the failure paths are what an agent actually hits.
- Mutating commands are one undo entry each, named the way the editor's
  equivalent is named.

## Phases

1. Delete `run_tooling`, `ToolingRequest` and `parse_run_options` from the
   engine; move schema export into the project template's `main`; update the
   editor's Build and Play path and `docs/api/engine.md`.
2. Promote `document/` and `preview/` into the shared headless authoring
   library; `editor/` links it and keeps passing its tests unchanged.
3. `cli/` with the command table, output writers, exit codes, and the
   read-only commands: `help`, `project info`, `scene tree`, `scene show`,
   `component types`, `asset list`, `validate`. Read before write.
4. Detached mutations: entity structure, transforms, component add, remove and
   set, and `asset move` and `remove`, with the project lock, `--dry-run`,
   the save guard and `apply` for batches.
5. `diff`, `status` and `conflicts` over the document model.
6. `open`, `project build`, `schema export`, `run`, `test`.
7. Attached sessions: the editor endpoint, `session attach`, forwarding
   through `Document::apply`, the refusal and the visible indicator.

Each phase is usable on its own and none of them requires the next.

## Open questions

- Where the shared authoring library lives and what it is called. It is not
  engine, because it is authoring tooling over the engine, and it is no longer
  editor. A fourth top-level directory is the honest answer but adds a project
  to the build.
- Whether the editor advertises its endpoint by a file under
  `<project>/.voxel-editor/` or by a per-user registry. The former is simpler
  and the directory is already uncommitted; the latter survives two editors on
  two projects more cleanly.
- Whether `voxel render`, an offscreen frame to a PNG so an agent can see what
  it built, is worth the headless Vulkan path it needs. It closes the agent's
  verification loop, which nothing else in this design does, but the renderer
  is tied to a swapchain today and that is not a small change.
- Whether attached mutations should be batchable into one undo entry, so an
  agent making twelve related edits does not cost the human twelve `Ctrl+Z`.
