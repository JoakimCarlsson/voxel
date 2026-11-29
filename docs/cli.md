# The command line

`voxel` is the command-line front end onto the same documents and commands the
editor drives. It is not a scripting layer and not a second authoring model:
every mutation goes through the same commands the editor's menus issue,
validated against the same component schemas, and applied by the same Rust
crate, `voxel_authoring`, which the `voxel_cli` crate calls directly. This page
is the reference.

```sh
voxel scene tree Levels/arena.scene
voxel entity create Levels/arena.scene --type voxel.point_light --name "Key light"
voxel component set Levels/arena.scene#91c4... voxel.point_light.range=6.0
voxel project build
```

## Getting it on the PATH

```sh
cargo build -p voxel_cli   # target/debug/voxel; `make build TARGET=cli` runs the same
cargo test -p voxel_cli
make env                   # build voxel and voxel_editor with --release and put target/release on the PATH, idempotently
```

`make env` appends to `~/.profile`, `~/.bashrc` and `~/.zshrc` behind a
`# voxel-env:<dir>` marker on Unix, and prepends the directory to the user
`Path` on Windows. It warns when another `voxel` is earlier on the PATH and
says to open a new terminal, because neither an already-sourced shell nor a
running `cmd` picks the change up.

## Finding the project

`voxel` runs inside the project it edits. It walks up from the working
directory until it finds a `project.voxel`, the way git finds `.git`.
`VOXEL_PROJECT` overrides the walk. There is no project flag: `cd` is the flag.

The registry it validates against is the built-in component types, which live in `crates/voxel_document/src/builtin_schema.rs`, plus the
project's exported [game schema](api/authoring/game-schema.md) when one is
beside the game binary. A schema older than the executable is refused rather
than used, with the same check that blocks Play, because an agent editing game
components against a stale schema is writing against a contract that no longer
exists. The commands that exist to report or repair that state — `schema`,
`doctor`, `project build`, `open`, `run`, `test` and `session` — report it
instead.

## Addressing

A `Guid` names a node inside a document but not which document, so an address
carries both:

```text
Levels/arena.scene#3f2a1c...          entity 3f2a1c in that scene
Ui/hud.ui#3f2a1c...                   entity 3f2a1c in that interface
8d41...#3f2a1c...                     the same, by the document's asset Guid
Levels/arena.scene#3f2a1c...@9b02...  entity 9b02 inside prefab instance 3f2a1c
```

The document is a project-relative path or the asset `Guid` from its `.meta`;
both resolve through the asset index. The `@` suffix names an entity inside a
prefab instance and is what `instance override` and `instance revert` address.
Every mutating command prints the address of what it created or changed.

## Commands

| Command | Does |
| --- | --- |
| `voxel project init\|info\|build` | Create a project, report its settings, or run its build steps. |
| `voxel project publish <directory>` | Build, then write the game executable (named after the project), a `project.voxel` and `assets.pak`, a pack of the scenes and everything they refer to, into that directory, which then runs on its own. `--no-build` publishes the executable as it is built now, `--debug` ships the unoptimized build. Which scenes and extra files ship is `publish_scenes` and `publish_include` in `project.voxel`. See [Publishing](api/project.md#publishing). |
| `voxel scene new\|tree\|show\|validate` | Create a scene, print its hierarchy, print one node, or report diagnostics. |
| `voxel scene settings` | Read and write environment, acoustics, physics, destruction and starting camera. |
| `voxel prefab new\|apply\|unpack` | Prefab authoring and instance reconciliation. |
| `voxel ui new` | Create an interface document; the `entity` and `component` verbs edit it like any other. |
| `voxel entity create\|delete\|rename\|reparent\|reorder\|show` | Entity structure, one undo entry each. |
| `voxel entity transform` | Read and write local transforms. |
| `voxel component add\|remove\|set\|reset\|list\|types` | Component edits and registry introspection. |
| `voxel instance override\|revert` | Prefab instance property overrides. |
| `voxel asset list\|find\|show\|reimport` | The asset library and `.meta` identity. Audio assets report format, channels, sample rate, duration and streaming policy, a `.audio` resource reports its selection mode, ranges and entries, and an `.anim` clip reports its name, duration, loop mode and tracks. A `.particles` effect lists as `particles`. |
| `voxel asset move\|remove\|folder` | Move, delete and create, carrying the `.meta` and journalling the move. |
| `voxel anim new\|show\|set` | Create an animation clip, print its tracks and keys, or change its name, duration, loop mode and step. |
| `voxel anim track-add\|track-remove` | Add and remove tracks, naming the kind (`position`, `rotation`, `scale`, `active`, `event`), the target entity path and the interpolation (`linear`, `nearest`, `cubic`). |
| `voxel anim key-set\|key-remove` | Write and remove keys: `x,y,z` for position and scale, `x,y,z,degrees` for rotation, `true`/`false` for active, a name for an event. `--transition` and `--ease` set the key's outgoing easing. |
| `voxel anim marker-set\|marker-remove` | Name a time in the clip, or drop the name. |
| `voxel particles new\|show` | Create a particle effect, or print it as its JSON form with its validation problems. |
| `voxel particles set <effect> <key>=<value>...` | Write effect settings by dotted key path, as the file names them: `amount=200`, `draw.sprite=smoke`, `emission.box_extents=1,2,1`, `parameters.scale.maximum=2`. A value is read as the kind the key already holds; a value starting with `[` or `{` is JSON, which is how curves and ramps are written, and an asset reference such as `sub_emitter.effect` takes a project path or `none`. An unknown key, a value the key cannot hold, an unknown enumeration name and a change that would leave the effect invalid are all refused, and nothing is written. |
| `voxel apply <file>` | A file of commands, under one lock, as one undo entry. |
| `voxel validate` | The whole project: identities, sidecars, references, overrides. |
| `voxel behavior new` | Scaffold a Rust behaviour in `src/behaviors` and register it in `src/behaviors/mod.rs`. |
| `voxel behavior new --with <recipes>` | Scaffold it over working examples of the engine capabilities it needs. |
| `voxel behavior recipes` | The capabilities `--with` can start from, and what each one does. |
| `voxel schema export\|show\|diff` | Game schema, and whether it matches the built executable. |
| `voxel open` | Launch the editor (`voxel_editor`, found beside the `voxel` binary or on the `PATH`) on this project, or report the one already on it. |
| `voxel run` | Launch the game as a separate process and stream its output. |
| `voxel run --screenshot <path>` | Write one rendered frame and leave, for checking what a scene looks like without a human at the window. |
| `voxel run --frames <n>` | Run for `n` frames and quit, for a repeatable run that ends by itself. |
| `voxel render <path>` | Render one frame offscreen, with no window and no overlay. |
| `voxel profile capture <path>` | Run the game headless for `--frames` after `--warmup` and write a `.vprof` capture of every CPU zone, GPU zone and counter. |
| `voxel profile startup <capture>` | What startup, the first frame and warm-up cost, zone by zone. Needs no project. |
| `voxel profile summary\|counters <capture>` | Per-zone mean, self time, deviation and percentiles, or the counters, of a capture; `--sort self --top 10` lists the heaviest zones. Needs no project. |
| `voxel profile compare <base> <other>` | What got slower or faster beyond a threshold and a noise band, largest change first; `--fail-on-regression` exits nonzero when the frame did. |
| `voxel profile trace <capture> <path>` | Convert a capture to a Chrome trace for Perfetto. |
| `voxel test` | Run the project's tests with `cargo test`, filtered by `--filter`. |
| `voxel diff\|status\|conflicts` | Document-aware comparison against a revision, the working tree, or a merge. |
| `voxel session list\|attach\|status` | Find and talk to a running editor. |
| `voxel undo\|redo\|history` | Attached only: the editor's undo stack. |
| `voxel help\|version\|env\|doctor` | Discovery and diagnostics. |

`voxel help` prints the table and `voxel help <command>` one command's
arguments with their types and accepted values. Under `--format json` it emits
the whole table as data. Neither that nor `voxel component types` is
hand-maintained: both are generated from the structures that define them, so a
project's own component types are addressable with no CLI change at all.

Audio needs no commands of its own. An audio source is authored through the
same schema-driven component path as anything else, with the same validation,
dry-run, batching, attached-session and undo semantics:

```sh
voxel component add Levels/room.scene#<entity> voxel.audio_source
voxel component set Levels/room.scene#<entity> voxel.audio_source.resource=<asset>
voxel component set Levels/room.scene#<entity> voxel.audio_source.spatial=true
```

`voxel validate` and `voxel scene validate` diagnose missing clips, unreadable
or unsupported audio, invalid `.audio` entries, inverted distance or cone
ranges, unknown buses and more than one active listener. The CLI stays headless
throughout: it opens no audio device to inspect or validate an asset. An
offline `voxel audio render` for deterministic mixer tests is reasonable later;
interactive playback from the command line is not part of this module.

## One writer at a time, and batching

A mutating command takes an exclusive lock on the project for the milliseconds
it holds a document open, writes its own process id into
`<project>/.voxel-editor/voxel.lock`, and releases it on exit. A lock whose
process is gone is stale and is taken over, not reported. Read-only commands
take no lock.

`voxel apply <file>` reads a file of command lines, opens each document once,
applies them in order under one lock and saves once, as one undo entry. A
failure anywhere applies nothing. Lines beginning with `#` are comments and
quotes group an argument.

`--dry-run` is accepted by every mutating command and reports the command that
would be applied without applying it.

Assets are never moved, renamed or deleted with the filesystem: a `.vox` and
its `.meta` carry one identity between them. `asset move` and `asset remove`
move both and write the journal entry in `.voxel-editor/` the editor already
keeps, and `validate` is what catches it when someone used `mv` instead.

## Output and exit codes

`--format human|json|ndjson|tsv`, defaulting to `human` on a terminal and `tsv`
when piped. Results go to stdout, errors to stderr, and progress-carrying
commands stream events before their one result object. Under `--format json`
an error is an object on stderr carrying the exit code, a stable
machine-readable `error` key, the message, and the address and property it is
about when it has one:

```json
{"code": 5, "error": "property_out_of_range", "message": "Range is 0 to 50",
 "address": "Levels/arena.scene#3f2a1c", "property": "voxel.point_light.range"}
```

Results come in three shapes, and the format writers derive from them rather
than from per-command formatting code:

| Shape | JSON | Human | TSV | Commands |
| --- | --- | --- | --- | --- |
| Fields | One object | `key: value` lines | Two columns | Everything that changes something, plus `project info`, `scene show`, `asset show`, `schema diff\|export`, `session attach\|status`, `undo`, `redo` |
| Rows | An array of objects | A table of the scalar columns | A header and a row per entry | `help`, `component types\|list`, `asset list\|find`, `schema show`, `validate`, `scene validate`, `doctor`, `diff`, `status`, `conflicts`, `session list`, `history` |
| Tree | Nested objects with `children` | An indented tree | Flattened with a `depth` column | `scene tree` |

Columns whose value is an array or an object are left out of the human and TSV
tables and kept in the JSON, so `--format json` never loses what the narrower
formats cannot show.

| Code | Meaning |
| --- | --- |
| 0 | Success |
| 1 | General error |
| 2 | Usage error |
| 3 | No project, or the path is not a project |
| 4 | Document rejected: version mismatch, a stale schema, or a file that changed underneath the command |
| 5 | Validation failed: unknown component key, property out of range, missing prerequisite |
| 6 | Operation failed: build, save, launch |
| 7 | No running editor to attach to, or it refused |
| 8 | Tests ran and failed |
| 9 | The project is locked by another `voxel` that is still alive |
| 130 | Interrupted |
| 143 | Terminated |

Code 8 is separate from 6 on purpose: a failed test run is a result, not an
error, and an agent must not retry it.

Environment: `VOXEL_PROJECT`, `VOXEL_FORMAT`, `VOXEL_SESSION`,
`VOXEL_NO_COLOR`.

## Detached and attached

**Detached** is the default. No editor is running; the CLI opens the documents
it needs, applies commands, saves through `voxel_document`'s scene and prefab writers with
the project's `.voxel-editor/` backup directory, and exits. It refuses a save
whose file moved underneath it, the same refusal the editor makes.

**Attached** forwards to a running editor. The editor advertises a loopback
endpoint in `<project>/.voxel-editor/session.json`; `voxel session list` finds
it, and any command run with `--attach` reads and writes the editor's live
documents instead of the files. The editor applies the result through
its `Document::apply` on the main thread where it already drains its action queue,
so the change is visible in the viewport on the next frame, is one labelled
entry in the human's undo history that `Ctrl+Z` reverts, and leaves the
document dirty for the human to save.

The transport is a loopback socket carrying one JSON request and one JSON
response per command. It is not a shell and it evaluates nothing: the editor
answers `hello`, `document`, `apply`, `undo`, `redo` and `history` and refuses
everything else. The CLI sends the document it edited and the label to file it
under; the editor never runs CLI code and the CLI never runs editor code. Both ends of the protocol are in `voxel_authoring`.

**Project, Allow attached sessions** turns the endpoint off, and the status bar
shows the session's name and how many edits it has served, so an agent can
never edit a project someone has open without that being visible.

## Seeing what was built

`voxel run --screenshot shot.png --after 120` runs the game, writes frame 120
to a PNG and exits. The pixels come from the renderer's colour attachment
rather than from the screen, so nothing needs focus and nothing else can end
up in the picture. `--after` gives the scene time to load and anything falling
time to settle.

`voxel render shot.png --after 120` does the same without opening a window at
all. It renders into an image the engine owns rather than into a swapchain, so
there is no surface, no presentation and no debug overlay in the picture, and
it runs where no display does. Frames are stepped at a fixed sixtieth of a
second rather than at wall-clock speed, so `--after 120` always means the same
two seconds of simulation and the same picture comes back every time. `--width`
and `--height` size the frame.

`voxel run --frames <n>` is the windowed counterpart for a run that has to end
by itself: it plays for `n` frames and quits, without writing anything.

`voxel profile capture base.vprof --frames 600` runs the same headless loop
with `--profile`, after 60 frames marked as warm-up, and `voxel profile
summary`, `compare` and `trace` read the result. See
[Profiling](profiling.md).

The game reads these itself and fills `RunOptions` from them through
`voxel_engine::parse_run_options`; `voxel project init` writes a `main.rs` that
does. A project whose `main` predates it ignores them.

## Writing a behaviour from the command line

A behaviour that has to cast a ray, read the mouse or push a body needs engine
calls that no amount of reading the command table will reveal. `voxel behavior
recipes` lists the capabilities the scaffolder knows, and
`voxel behavior new carry --with input,ray-cast,rigid-body` writes a behaviour
that already does each of them: the `use` declarations, the tuning properties with their
ranges, the `apply_property` branches that read them, and small working methods
like `look_at()` and `drive()`. What comes out compiles and runs before it is
edited, so the engine's API arrives as code rather than as documentation the
CLI would have to carry and keep true.

See also: [The editor](editor.md), [Authoring model](authoring.md),
[Architecture](architecture.md).
