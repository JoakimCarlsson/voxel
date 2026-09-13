# Editor

The engine has reached the point where its subsystems cannot be developed
without seeing them. Placing a model correctly, tuning a light, timing a
motion or shaping a particle effect all require looking at the result and
adjusting it, and today every one of those adjustments costs an edit, a
compile and a run. The editor exists to remove that loop.

This document records what the editor is, how it relates to the engine and
the game, and the decisions taken so far. It is not a plan.

## The problem

Every subsystem added to the engine from here on has the same shape: values a
person has to see to get right.

- Where a held object sits relative to the first-person camera.
- How a motion is timed and posed.
- What a particle effect looks like over its lifetime.
- How a material reads under the scene's lighting.
- Whether a light's range and falloff look right in the room it is in.

None of these can be judged from source. Without an editor each one is edited
blind, compiled, run, observed and edited again. The cost is paid once per
iteration, forever, by every subsystem.

The editor is the answer to that class of problem, not to any single
subsystem. Animation is one example of it. Particles will be another.

## What the editor is

A live view of a scene, running the real engine, that can be edited while it
runs. Whatever changes, the result is visible immediately.

Every subsystem gets its authoring surface on top of that one view: a panel
for its values, gizmos in the viewport for its spatial properties. The view is
shared; the subsystem support is additive.

## How it relates to the engine and the game

This repository is the tool. `engine/` is the library and `editor/` is the
program built on it. Together they are what Godot ships as an editor binary.

A game is not part of this repository. A game is a **project**: a directory of
assets, prefabs and levels that the editor opens, kept wherever its author
keeps it. Cloning the engine source is something you do to work on the engine,
not to make a game with it.

`game/` exists here because there was no editor. It is a demo built alongside
the engine to exercise it, and it stays useful as a test harness, but it is
not the model for how games are made on this engine.

The editor and a game are connected by **files, not code**. The editor writes
scene and asset files; the game reads them through the same engine loaders the
editor used to display them. There is no export step and no editor-specific
runtime, which is what makes the editor's view trustworthy: it is the engine
drawing the same data the game will draw.

### Open: where a game's code lives

Godot needs no compiler on the game side. Logic is GDScript, and shipping is
an engine binary plus the project's data, which is why a Godot project is only
a folder of content.

This engine has no scripting, so a game's behaviour is compiled C++, and that
code has to live somewhere. Either a project carries its own C++ that links
the engine and produces its own executable, or a player binary loads a
project's data and the game-specific code is built into it. That decision is
not made yet, and it shapes what a project directory contains.

## Decisions taken

### The editor is a separate project at `editor/`

Standalone, with its own project declaration, options and tests, buildable
without the root project, the same way `engine/` is. The dependency direction
is `editor -> public engine API`, never the reverse. The editor does not link
`game/` and knows nothing about it; `game/` is a demo of the engine, not part
of the tool.

### Dear ImGui, not an engine-native UI toolkit

Godot builds its editor out of its own engine: the same `Control` nodes,
`Theme` and scene system that games use. No ImGui anywhere.

That works for Godot because it already had a full retained-mode UI system,
since its games need one. The editor came nearly free as a consequence of
having built it. That is not a reason to build one.

Taking the same route here would mean writing a widget toolkit first, and an
editor needs the hard version of one: docking, trees, property grids,
multi-column tables, drag and drop, scroll containers, modal dialogs. That
work would block the editor, which is needed now, behind a UI system whose
requirements are not yet known.

Dear ImGui is already vendored, already wired to SDL3 and Vulkan, and is built
for exactly this. The editor uses it.

This decides nothing about game UI. Games on this engine will eventually need
menus and HUDs, and the engine can grow a runtime UI for them independently,
on its own schedule, shaped by what games actually need. The split is normal:
an immediate-mode toolkit for tools only the team ships, a separate runtime UI
for what players see.

The cost accepted is appearance. An ImGui editor looks like an ImGui editor.
For an in-house tool that is a fine trade.

### One context, owned by the engine; configured by the app

There is exactly one Dear ImGui context and one window, and the engine creates
both. This is not a preference. Initializing the Dear ImGui Vulkan backend
requires the instance, physical device, device, queue and attachment formats,
and initializing its SDL3 backend requires the window; none of that is
reachable from outside the engine, and none of it should be.

The editor links the engine and uses that context directly. Dear ImGui is
already a public dependency of `voxel_engine`, so its headers arrive by
linking. The editor must not vendor its own copy: two builds mean two
contexts, and the backends can only be initialized once against a given window
and device regardless.

What changes is who decides how the interface looks and behaves. Today the
engine fixes all of it when it creates the context: no settings file, keyboard
navigation only, the default dark style, engine fonts. An editor needs docking
enabled, a settings path so its layout persists, and its own palette and
fonts.

So configuration moves to the application, through a hook called after the
context and backends are created and before the first frame, mirroring the
input hook that already exists:

```cpp
virtual void configure_input(InputMap& input_map);
virtual void configure_ui();
```

A game overrides nothing and behaves as it does now. The editor overrides it
and owns its own appearance.

The engine's own interface becomes opt-out for the same reason. Its heads-up
display and debug panel are drawn unconditionally today; the editor needs the
whole surface. `App::debug_ui` stays as it is, since drawing into the engine's
debug panel is the right shape for a game and simply not what an editor uses.

SDL stays unexposed. The editor needs capabilities SDL provides — file drop
from the desktop, cursor shapes, clipboard, native file dialogs — not SDL
types. Those become small public additions expressed in engine terms, which
keeps the boundary intact and is the better API regardless.

### The document is data, the scene is a view

The editor's document is engine data on disk. The live `Scene` it displays is
produced from that document and is disposable.

Edits flow one way: change the document, and the view follows. The view is
never the source of truth. This is Godot's split between a saved scene and the
live node tree it instantiates, and it is what keeps the thing on screen from
drifting from the thing that gets saved.

The engine already provides both halves. `Prefab` is a flat node list with
names, transforms, parent indices and typed payloads; `save_prefab` and
`load_prefab` persist it; `instantiate_prefab` builds a live `Scene` from it
and hands back the handles it created, which is the index between document
nodes and scene entities.

### Several documents open at once

The editor holds a list of open documents with one current, the way Godot does
with scene tabs.

Godot's `EditorData` keeps a vector of edited scenes, each carrying its own
root, path, file modification time, selection, selection history and an undo
history id. `EditorUndoRedoManager` then keys its histories by that id, and
each history tracks its own saved version, which is what makes a per-tab
unsaved marker work at all. Undo applies to the history of whatever is
current, not to one global stack.

The same applies here: the document layer holds a list rather than a single
document, history is keyed per document and carries its own saved version, and
the unsaved marker is per document.

One deliberate difference. Godot keeps every open scene's node tree alive and
swaps which one is displayed. Live documents here own voxel grids and their
GPU residency, so only the current document has a preview scene; the others
are their data alone until they become current.

### Two kinds of settings

Godot separates them by location. `EditorPaths` resolves a per-user config,
data and cache directory belonging to the editor itself, and separately a data
directory inside the project. Per-user settings hold the interface: theme,
display scale, shortcuts, dock layout. Project settings hold what everyone
working on the project shares, and are committed.

The same split holds here. The editor's own settings and its window and panel
layout live in a per-user configuration directory. Per-project editor state
lives in a directory inside the project that is not committed. Nothing the
editor owns for its own sake is written into a project's source tree, because
that is what turns a second person on the project into a merge conflict on
every commit.

### Assets reload when they change on disk

`AssetLibrary` caches by path and never invalidates, so a model edited in
another program while the editor is open goes unnoticed until a restart. For
files being iterated on, which is most of them, that is the common case rather
than an edge case.

Godot's approach: `EditorFileSystem` keeps a file cache keyed by path holding
each file's modification time, scans on a background thread, and runs a second
thread for change detection. The scan is triggered when the application
regains focus, with an option to also run it on a timer while unfocused.

The same shape, smaller, applies here. Compare modification times, drop the
affected entries from the asset cache, and rebuild the previews that depend on
them. Triggering on focus is what catches the case that matters: leaving the
editor, editing a model elsewhere, and coming back.

### Running the game is a launch, not a mode

The editor does not run the game inside itself. It launches the game as a
separate process pointed at what is being edited. Editing continues while it
runs, and a crash in the game leaves the editor and its unsaved work intact.
This is what Godot does.

The process is spawned with its output piped back and drained into the console
panel, from the start rather than later. On Windows a spawned windowed process
writes its standard output nowhere visible, so without capture a game that
fails to start — a missing asset, a bad level path, a device that would not
initialize — shows a window that vanishes and explains nothing. That is the
common outcome the first several times the button is pressed, and it is
exactly when there is least to go on.

SDL already provides what this needs and the engine already links it:
`SDL_CreateProcess` with piped standard I/O hands back an `SDL_IOStream` to
read, alongside waiting for and killing the process, with no per-platform code
to write.

Godot runs a full debugger protocol across this boundary — remote scene tree,
profiler, expression evaluator. That remains available later. Captured output
is the floor, and it stays useful after a richer channel exists.

### Authoring is data; triggering stays in C++

There is no scripting layer, so game logic stays compiled C++. That boundary
is narrower than it first appears, and the distinction matters:

- **Data**, authored in the editor: poses, timings, curves, offsets, colours,
  ranges, emitter shapes, layouts, attachment points. Everything iterated on.
- **Code**, compiled: the line that says *play this*, *spawn that*, *equip
  this*. It does not change when the data is tuned.

Motion, effects and placement are data. They belong in the editor even though
the systems that consume them are engine code.

## Structure

### Layering

Dependencies point down. Nothing below knows about anything above it.

```text
panels          interface only; read state, issue commands, never mutate
   |
viewport        camera, ray picking, tool dispatch, gizmos
   |
preview         document -> live Scene, node/entity index
   |
commands        mutations on the document, with undo
   |
document        the edited data, its path and dirty state
```

The bottom two layers hold most of the logic that can be wrong and neither
needs a window, so they are tested headlessly in `editor/tests/`, the same way
`voxel`, `physics` and `core` are.

### What grows

The core layers are written once and then largely stop changing. What grows
without bound is one slice per engine subsystem being authored: lights and
voxel bodies now, particles, materials and animation later. Each slice needs
the same things — property drawers, viewport gizmos, and sometimes a panel of
its own.

The structure is organized around that growth rather than around file kinds.

```text
editor/
  CMakeLists.txt
  src/
    main.cpp
    app/            editor app, panel registry, actions, shortcuts, settings
    document/       document, command, history, selection
    preview/        document to Scene, node/entity index, editor camera
    viewport/       viewport, ray picking, tool dispatch, transform gizmo
    panels/         hierarchy, assets, console: the subsystem-agnostic ones
    subsystems/     one folder per engine subsystem being authored
      light/
      voxel/
    run/            launching the game
  tests/
```

The four middle folders are horizontal, and have to be: a document layer that
is per-feature is not a document layer, and Godot does not slice its undo
system per feature either. They are bounded. Everything unbounded lives under
`subsystems/`.

### The rule

Adding support for a new engine subsystem means adding one folder under
`subsystems/` and registering it. It never means editing `viewport/` or
`document/`. When it does, the interfaces those expose are wrong. That is the
pressure test for this structure, and it is worth applying deliberately the
first time a second subsystem is added.

Two interfaces therefore have to exist before there is anything to plug into
them:

- **Inspector contribution.** Given a selected node of some kind, draw its
  properties and emit commands. Godot's `EditorInspectorPlugin`, with its
  `can_handle` and `parse_property` pair.
- **Gizmo contribution.** Given a node of some kind, draw handles, hit-test
  them, and commit a command on release. Godot's `EditorNode3DGizmoPlugin`.

Get those right and a new subsystem is a folder drop. Get them wrong and every
subsystem edits the core, which is the situation this structure exists to
prevent.

### Why this shape

C++ gets no encapsulation from directories. There is no package visibility, so
a folder buys nothing the include graph does not already decide; nesting only
lengthens paths and creates churn when files move. The convention that follows
is one directory per cohesive module, flat inside, split when a module grows
past roughly twenty or thirty files.

This engine already works that way: `engine/physics/` is twenty-five flat
files, `engine/renderer/` about twenty. Lumix, the closest comparable C++ and
Dear ImGui editor, keeps its entire editor in about twenty flat files under
one module folder. Godot, which is far larger, keeps a handful of core files
at its editor root and a folder per feature area beneath it, where a folder
such as `run/` holds that feature's process handling, interface and panel
together.

The layout above is the second of those, chosen because the subsystem slices
are expected to keep arriving. Sources are listed explicitly in CMake rather
than globbed, so the folders cost nothing at build time.

## Appearance

### Default layout

The arrangement Godot uses, and which the editors worth imitating converge on:
the hierarchy and the inspector facing each other across the viewport, assets
below the hierarchy, output along the bottom.

```text
+---------------------------------------------------------------+
| menu bar                            [ Play ]                   |
+-------------+-----------------------------+-------------------+
| Hierarchy   | warehouse | hammer          | Inspector         |
|             |-----------------------------|                   |
|             |                             | Transform         |
|             |         viewport            |   position        |
|             |                             |   rotation        |
|-------------|                             |   scale           |
| Assets      |                             |                   |
|             |                             | Vox               |
|             |                             |   file            |
|             |                             |   body            |
+-------------+-----------------------------+-------------------+
| Console                                                       |
+---------------------------------------------------------------+
```

Open documents are tabs across the top of the viewport. Dear ImGui persists
whatever the user rearranges, so this is a starting layout rather than a fixed
one, and a menu command restores it.

### Style

An interface built with Dear ImGui announces itself through two things before
any colour is considered: the bundled bitmap font, and rounded corners on
everything. Replacing the font with a real user interface face at a sensible
size, and taking rounding to nearly zero, does most of the work.

The rest is density. Tool interfaces are tight: small frame padding, thin
one-pixel borders, short rows, and labels aligned in a column against their
controls rather than flowing inline. Laying property rows out as two-column
tables, label left and control right, is what makes an inspector read as an
inspector instead of a debug window.

Starting values, all multiplied by the display scale:

| | |
| --- | --- |
| Window, child, tab rounding | 0 |
| Frame, grab, popup rounding | 2 |
| Window, child, frame border | 1 |
| Frame padding | 6, 3 |
| Item spacing | 6, 4 |
| Window padding | 6, 6 |
| Indent spacing | 14 |
| Scrollbar size, rounding | 10, 0 |

Display scale is read from the system and is settable, the way Godot's is,
since the window is already created at high density. Every size above and the
font are scaled by it, so it is decided once at startup rather than threaded
through the interface.

### Palette

Dark, neutral, low contrast between surfaces, with a single accent reserved
for selection, focus and drag targets. Surfaces get lighter as they get
closer to the user.

| Role | Value |
| --- | --- |
| Viewport surround | `#141416` |
| Window background | `#1b1b1e` |
| Panel background | `#212125` |
| Title bar, inactive tab | `#26262b` |
| Active tab | `#2e2e35` |
| Input field | `#2a2a2f` |
| Input hovered | `#32323a` |
| Input active | `#3a3a44` |
| Border | `#34343c` |
| Text | `#d6d6da` |
| Text, secondary | `#9a9aa2` |
| Text, disabled | `#66666e` |

The accent is the one deliberate choice, because it is the colour the editor
will be recognized by. A muted amber such as `#d99a4e` reads as a tool and
avoids the default blue that marks an interface as untouched; a desaturated
blue is the conventional alternative. Whichever it is, it appears only on
selection, keyboard focus and drop targets, never as decoration.

Semantic colours are separate from the interface palette and are not
restrained, since they carry meaning in the viewport:

| Role | Value |
| --- | --- |
| X axis | `#d1544f` |
| Y axis | `#7bb04a` |
| Z axis | `#4a82d1` |
| Warning | `#d9a441` |
| Error | `#d1544f` |

## Basing this on Godot

Godot is MIT and so is this project, so its editor is a legitimate source to
work from, and it is the best-documented example of this design. It should be
read closely and borrowed from deliberately.

What transfers is architecture and algorithms, not source. Godot's editor is
built on its own `Control` node system and, in the case of the inspector, on
`ClassDB`/`Variant` reflection this engine does not have. Against ImGui and
typed C++ handles the code does not port even where the ideas do.

Worth taking:

| From Godot | What it is |
| --- | --- |
| `editor/scene/3d/node_3d_editor_viewport.cpp` | The live scene view. The editor camera renders the same world the edited scene lives in; editor-only geometry is separated by visibility layers rather than by a second world. |
| `editor/scene/3d/node_3d_editor_gizmos.h` | The gizmo handle protocol: read the value, drag sets it live, release commits it with undo. A clean contract for every subsystem's spatial editing. |
| `editor/gui/create_dialog.cpp` | Subsequence search with a weighted score. Short and directly reusable. |
| `editor/inspector/editor_resource_preview.cpp` | Thumbnail cache: background generation, on-disk cache keyed by path hash, with source mtime and hash in a sidecar for invalidation. |
| `editor/editor_undo_redo_manager.h` | Undo history per document with a saved version, which is what makes per-document dirty state work. |
| `editor/plugins/editor_plugin.h` | The shape of a subsystem plugging into the editor: claim a selection, take viewport input, draw an overlay, save its own state. |

Not applicable: the dock manager and layout system, which ImGui provides; the
theme system; and the reflection-driven inspector, which becomes hand-written
property drawers per component kind.

## Known engine changes

**A viewport that lives in a panel.** The engine composites the scene to the
swapchain at window size and draws the interface over it. A viewport inside a
panel needs the engine to render a scene into an offscreen target of arbitrary
size and return something the interface can draw. The offscreen pass already
exists; its size is tied to the window and its result is composited
full-screen. This one is worth exposing publicly on its own merits rather than
as an editor concession, since games want render to texture too, for mirrors,
cameras, portals and minimaps. Until it exists the interface can be built over
a full-screen render, and the difference is confined to where the viewport
gets its rectangle from.

**Interface configuration in the application.** The `configure_ui` hook
described above, and making the engine's heads-up display and debug panel
opt-out rather than unconditional.

**Desktop capabilities from the platform layer.** File drop from the desktop,
cursor shapes, clipboard and native file dialogs. All are things SDL already
provides and the engine does not yet surface, expressed as public API in
engine terms rather than as SDL handles.
