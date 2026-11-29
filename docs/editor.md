# Editor

The editor is a live view of a scene, running the real engine, that can be
edited while it runs. Whatever changes, the result is visible immediately.
Every engine subsystem gets its authoring surface on top of that one view: a
panel for its values and gizmos in the viewport for its spatial properties.

The editor is the Rust crate `crates/voxel_editor`, a library and the
`voxel_editor` binary. It is built on its own UI toolkit, `voxel_gui`, and on the
engine's Rust crates: `voxel_authoring` for documents and commands,
`voxel_stage` for the live scene, `voxel_assets` and `voxel_particles` beneath
it, and `voxel_render::Renderer` and `voxel_window` for the device and the
window. It runs its own frame loop on `voxel_window`. The dependency direction
is `editor -> authoring -> engine crates`, never the reverse. The editor links
no game and knows nothing about one.

## Running it

```sh
make run                    # Build and start the editor (cargo run --release -p voxel_editor)
make debug                  # Build and start a debug editor
make build                  # Build the editor without running it
make env                    # Put voxel and voxel_editor from target/release on the PATH
voxel_editor path/to/project
```

With no project argument the editor reopens the last one. `voxel open` from the
[CLI](cli.md) starts it on a project.

The editor can also draw without a window, which is how its interface is
checked on a machine with no display and no pointer. A capture renders
offscreen, writes a PNG and exits:

```sh
voxel_editor path/to/project --capture out.png --frames 6 --size 1600x900
```

| Option | Effect |
| --- | --- |
| `--capture <png>` | Render offscreen and write the last frame to a PNG instead of opening a window |
| `--frames <n>` | Frames to run before the capture, 4 by default |
| `--size <W>x<H>` | Size of the target in pixels, 1600x900 by default |
| `--scale <factor>` | Display scale factor of the run, 1 by default |
| `--scene <path>` | Scene to open, relative to the asset root or absolute |
| `--select <name>` | Select the node with that name once the scene is open |
| `--tool <name>` | Tool to start with: `select`, `move` or `rotate` |
| `--game-tab` | Show the Game tab instead of the Scene tab |
| `--effect <path>` | Open a particle effect in the Particle Effect panel |
| `--clip <path>` | Open an animation clip in the Animation panel |
| `--show <dialog>` | Open `settings`, `project`, `publish` or `quit` before the capture |
| `--project <path>` | The project, as an alternative to the first bare argument |

The editor and a game are connected by files, not code. The editor writes
`.scene` and `.prefab` files; the game reads them through the same loaders, and
realises them through the same walk, `voxel_scene::realize_document`, that the
editor's preview uses. There is no export step and no editor-specific runtime,
which is what makes the editor's view trustworthy.

## Projects

A game is not part of this repository. A game is a **project**: a directory of
assets, prefabs and levels that the editor opens, kept wherever its author
keeps it.

| Path | Contents | Committed |
| --- | --- | --- |
| `<project>/project.voxel` | Project settings: name, asset root, startup scene, the game executable to launch and its arguments. | Yes |
| `<project>/**/*.meta` | One committed sidecar per `.vox`, `.scene` and `.prefab`, holding that asset's identity. | Yes |
| `<project>/.voxel-editor/` | Per-project editor state: open documents, hierarchy expansion per document, expanded and selected Project folders, previous versions of saved files and asset-move journals. Carries its own `.gitignore`. | No |
| The per-user configuration directory | The editor's own settings (`editor.ini`) and its dock layout (`layout.json`). | Not in the project at all |

Nothing the editor owns for its own sake is written into a project's source
tree, because that is what turns a second person on the project into a merge
conflict on every commit. The per-user directory comes from
[`voxel_window::preference_directory`](api/desktop.md).

Assets reload when they change on disk, while the editor is running. The
engine watches the project with the operating system's own notifications
through [`ProjectTree`](api/project-tree.md) and the editor drains the changes
each frame, so editing a model in another application updates the viewport
without touching the editor first. Bursts are coalesced, because every
application saves by writing a temporary file and renaming it. Where a platform
has no watcher the editor falls back to rescanning when the window regains
focus. A save whose file changed since it was opened is refused rather than
silently overwriting the other edit.

References store an asset's identity from its `.meta` sidecar, so moving or
renaming a model in the project does not break the scenes that use it. Two
assets carrying the same identity are reported when the project opens and are
repaired explicitly, never guessed.

## Documents

The editor's document is engine data on disk: a
[scene, prefab or interface asset](api/authoring/scene-asset.md) over the
shared
[entity document](api/authoring/entity-document.md) record model. Entities have
persistent identifiers, a transform and a list of component records; prefab
instances place a reusable hierarchy with their own placement and property
overrides. A scene document adds scene settings: the environment, the
physics settings, the destruction settings and the starting camera. An interface document holds
entities carrying `Interface` components and previews inside the Scene panel;
[docs/ui.md](ui.md) describes it.

The Scene Settings inspector groups rendering controls under Graphics Settings:
Shadows, TAA, Fog, Background & Sky, Ambient Light, Ambient Occlusion, and
Exposure & Tone Mapping. Physics Settings groups Simulation (gravity, fixed
step, substeps, continuous collision), Contacts and Sleeping, and a scene applies
them when it loads. General Settings holds destruction and the starting
camera. TAA can be disabled or given less history; the soft-shadow toggle and
softness scale affect shadow rays across the scene while each light keeps its
own authored size.

The live `Stage` it displays is produced from that document by
[`realize_document`](api/scene/scene-realization.md) - the same walk the
game uses, through the stage's adapters - and is disposable.

Edits flow one way: change the document, and the view follows. The view is
never the source of truth.

The current document is the root row of the hierarchy, named after the file
and carrying the unsaved marker, with its entities under it - so the scene is
visible as the thing that contains them rather than as a tab strip of its own.
Entities without components show folder icons that reflect whether their children
are expanded. Each document's collapsed rows are restored when the project is
reopened; the Project panel also restores its open folders and selected folder.
Undo history is per document and carries its own saved version, so the unsaved
marker is per document and undo applies to whatever is current. One deliberate
limit: live documents own voxel grids and their GPU residency, so only the
current document has a preview stage; the others are their data alone until
they become current.

## Running the game

The editor does not run the game inside itself, and contains no game code. It
has no play mode of its own. Play is Save and Play: the selected scene and any
dirty prefab documents are saved first, and cancelling or any save failure
cancels Play. It then launches the program the project names in `project.voxel`
as a separate process in the asset root, passing `--scene`, with its output piped
back into the console panel.
While the game runs, edits to the played scene's environment settings in the
inspector also update its rendering immediately, including bloom, TAA, fog and
the other environment controls. These edits remain ordinary undoable scene
edits and are saved with the document as usual.

A game's own component types reach the editor as data. A successful build
exports a [game schema](api/authoring/game-schema.md) beside the executable;
the editor reads it, edits those components without running any game code, and
blocks Play when the schema does not match the built executable. **Build and
Play** builds, refreshes the schema, saves and launches in one step. Editing a
serialised value never needs a rebuild; changing the Rust does.

The centre of the editor is two tabs, **Scene** and **Game**, and Play selects
the Game tab. The game is not stretched to the panel: it is given the
resolution the Game tab asks for. **Free Aspect** takes whatever shape the
panel is, a ratio letterboxes inside it, and a named resolution is fitted into
the panel and never blown up past one drawn pixel per target pixel. The
**Scale** slider zooms from there, and the figure beside it is the scale the
view actually ended up at, not the slider's own position - a 2560x1440 game in
a panel half that wide reads `0.50x`. Zooming stops at the panel edge, because
the game is a real window placed over the panel rather than an image that
could be cropped. The chosen resolution and zoom are remembered across
sessions.

| Entry | Surface |
| --- | --- |
| Free Aspect | The whole panel |
| 16:9, 16:10 | That ratio, letterboxed and centred |
| Full HD, WXGA, QHD, 4K UHD | That resolution, fitted and centred |

Because the renderer draws the scene into the open middle of the window and the
central dock node is pass-through, the Game tab paints an opaque backdrop over
the entire node, its toolbar strip included. Without it the scene shows through
around the game.

Placing a real window over the panel needs a window system that lets one
process host another's window: on Linux that is X11, so the editor opens on the
X11 backend when it is available. Where it is not, on Wayland without
XWayland, the game still runs and its output is still captured, but it appears
as its own window beside the editor.

Editing continues while the game runs, and a crash in the game leaves the
editor and its unsaved work intact. Output capture is there from the start
because on Windows a spawned windowed process writes its standard output
nowhere visible, so without it a game that fails to start shows a window that
vanishes and explains nothing. See [`voxel_window::Process`](api/process.md).

While **Profile on Play** is ticked in the Profiler panel, Play also passes
`--profile <project>/.voxel-editor/profile/play.vprof`, and the panel follows
that file as the game writes it, keeping the newest 3600 frames. It shows the
frame graph, the selected frame's CPU and GPU zone trees and flame timeline, a
summary with mean, self and percentiles per zone, and the counters. **Save
As** keeps a capture and **Open** loads one, including those written by
`voxel profile capture`. What the zones mean is in [Profiling](profiling.md).

## Layers

Dependencies point down. Nothing below knows about anything above it.

```text
panels          interface only; read state, send commands, never mutate
   |
viewport        camera, ray picking, tool dispatch, gizmos
   |
preview         document -> live Stage, identity to entity mapping
   |
commands        mutations on the document, with undo
   |
document        the edited data, its path and dirty state
```

The bottom three layers hold most of the logic that can be wrong and none of
them needs a window, so they live outside the editor, in the Rust crate
`crates/voxel_authoring`, which the editor calls directly. It is tested
headlessly in the crate, the same way the engine crates are. The
[CLI](cli.md) uses the same crate, which is what makes an agent's edit and a
menu's edit the same command applied to the same document. Preview, which
builds a live `Stage` from a document, and the authoring camera stay in the
editor, in `crates/voxel_editor/src/preview/`, over `voxel_stage`.

```text
crates/voxel_authoring/
  src/
    document/       document, command, history, selection, document editing
    registry/       the component schemas of the engine and of a project's game
    session/        the session file, discovery and protocol an attached editor serves

crates/voxel_editor/
  src/
    main.rs         the binary: parses the options, runs a window or a capture
    app/            application, messages, state, host loop, layout, menus, dialogs,
                    actions, shortcuts, settings, theme, project workflows, session
    preview/        document to Stage, authoring camera
    viewport/       scene and game views, picking, navigation, gizmo drawing, transform gizmo
    panels/         hierarchy, inspector, project, console, profiler, animation,
                    the panel registry, property rows, search
    subsystems/     one folder per engine subsystem being authored
      animation/
      audio/
      camera/
      light/
      particles/
      ui/
      voxel/
    run/            launching and building the game, feeding its profile capture

crates/voxel_gui/         the toolkit, see "The toolkit boundary"
crates/voxel_stage/       the live scene the preview realizes into
crates/voxel_assets/      the typed asset library the stage loads models and effects from
crates/voxel_particles/   the particle simulation the stage steps
```

Tests sit beside the code as `#[test]` modules and run headless with
`cargo test -p voxel_editor`.

The horizontal folders are bounded: a document layer that is per-feature is
not a document layer. Everything unbounded lives under `subsystems/`.

### How a frame runs

`app::host` owns the loop. It feeds window events to the toolkit's `Gui` and to
the viewport, applies the messages the interface returns to `EditorState`,
builds the next interface from the state, then asks the `Renderer` to draw the
stage into the rectangle the viewport leaves open and the interface over it.
`app::message::Message` is the one enum of the application; each panel nests a
`Message` of its own in `panels::Message`, and a panel added by a subsystem
sends `panels::Message::Custom`, so panels are written without editing a
shared enum. Panels build their elements from `&EditorState` and never hold the
document: they send `voxel_authoring` commands through `EditorContext`, and a
gesture such as dragging a value previews with `Document::preview_*` and
commits as one undo entry.

### Panels and the dock

A panel is a `PanelEntry` in the `PanelRegistry`: an id, a title, an icon, a
slot (`Left`, `Right` or `Bottom`), a `view` function from the editor state to
elements, optionally an `update` for its own payloads, and optionally a
visibility setting that the View menu toggles. The built-in panels are
Hierarchy, Project, Inspector, Console, Profiler and Animation; the Particle
Effect panel and the audio selection-resource panel are added by their
subsystems. Panels in one slot share a tab group.

The panels sit in the toolkit's dock, a tree of splits and tab groups. The
default arrangement is the hierarchy above the project on the left, the
inspector on the right and the console, animation and profiler tabbed along the
bottom, around a central node that is left open. Panels can be dragged to
another group, split off, tabbed together and closed; **View, Reset Layout**
puts the default back.

### Layout persistence

The dock serialises to JSON in `layout.json` in the per-user configuration
directory and is rewritten whenever it changes. On start the saved arrangement
is loaded and reconciled with the panels the program has: a panel it lacks
joins the tabs of a panel in its slot, and one the program no longer has is
dropped. An unreadable file is reported in the console and the default is used.
The visibility toggles in the settings (`editor.ini`) open and close the panels
they govern.

### The toolkit boundary

The editor's interface is `voxel_gui`, a toolkit with no window and no device.
A screen is a function from the application's state to a tree of elements,
rebuilt every frame and generic over the application's message type; painting
registers the regions that take clicks, drags, wheel, keys, focus and drops, and
the `Gui` driver routes window events to them and returns messages. It draws into
a `voxel_ui` draw list that `voxel_render::UiPass` replays.

| Lives in | What |
| --- | --- |
| `voxel_gui` | Reusable controls with no knowledge of documents: flex layout, text, scroll areas, splits, popups and tooltips, buttons, checkboxes, text fields, drag values, sliders, combos, colour edits, tabs, trees, tables, menus, drag and drop with typed payloads, the dock, the canvas painter, the theme and the Inter and Lucide fonts |
| `voxel_editor` | Widgets that know the editor's data: property rows over component schemas, asset slots, the animation timeline, curve and gradient editors, the frame graph, and every panel |
| `voxel_ui` | The game's control tree. The editor uses it only to preview an interface document inside the Scene view |

A control that two panels could use belongs in `voxel_gui`; one that reads a
schema, a document or a stage belongs in `voxel_editor`. The game never links
`voxel_gui`.

## Attached sessions

The editor advertises a loopback endpoint in
`<project>/.voxel-editor/session.json` so [the CLI](cli.md) can edit the
documents it has open. A forwarded edit arrives as one labelled
`ReplaceStateCommand` applied through `Document::apply` where the editor
already drains its action queue, so it reaches the viewport on the next frame,
sits in the undo history as one entry, and leaves the document dirty for the
human to save. The editor answers `hello`, `document`, `apply`, `undo`, `redo`
and `history` and refuses everything else; it runs no CLI code and evaluates
nothing it is sent. **Project, Allow attached sessions** turns the endpoint
off, and the status bar names the session and counts the edits it has served.

## Adding a subsystem

Adding support for a new engine subsystem means adding one folder under
`subsystems/` and registering it in `register_builtin_subsystems`. It never
means editing `viewport/` or `document/`. When it does, the interfaces those
expose are wrong.

### Contribution interfaces

Five interfaces carry that, all in `app/subsystem.rs`. The first two claim a
component type by its stable key, so nothing dispatches on an enumeration:

| Interface | Responsibility |
| --- | --- |
| `InspectorContribution` | Return the rows of a specialised inspector for that component type. They are built with a `RowContext` bound to the document, so every edit is a command. Optional: a type with no contribution is drawn by the generic inspector from its registered properties. |
| `GizmoContribution` | Draw handles in the viewport for that component type into a `GizmoSink`. |
| `PanelEntry` | Own a dockable panel, added with `SubsystemRegistry::add_panel`. The app installs it in the panel registry without knowing what it is; the audio subsystem uses one for the `.audio` selection-resource editor and the particle subsystem for the Particle Effect panel. |
| `FrameContribution` | Run once a frame, and hear that the project changed or a document closed. The audio subsystem uses one to advance its preview mixer, duck it while the game runs and stop it on those two events. |
| `OverlayContribution` | Take the pointer over the Scene view. It is handed a pointer position in window pixels with the press, drag, release and cancel state, and returns whether it used the pointer. |

`OverlayContribution` exists because a subsystem can be two-dimensional.
`GizmoContribution` draws through `GizmoDraw`, which projects world points
through the camera, and picking in `viewport/` casts a ray against node bounds:
both are 3D by construction, and an interface control has neither a world
position nor a volume. Without a 2D interface, a canvas editor would have to
live in `viewport/` and know what a control is, which is exactly the coupling
the rule above forbids. So the viewport runs the overlays first and skips the
transform gizmo and the 3D pick for that frame when one reports that it used the
pointer, and it knows nothing about what any of them drew.

```rust
pub fn register(registry: &mut SubsystemRegistry) {
    registry.add_inspector(Box::new(AudioSourceInspector));
    registry.add_gizmo(Rc::new(AudioSourceGizmo));
}
```

Then add `audio::register(registry);` to `register_builtin_subsystems` in
`crates/voxel_editor/src/app/subsystem.rs`, the one place that names the
subsystems.

Property rows edit through the document with the gesture protocol: read the
value, a drag sets it live on the document so the preview follows, and release
commits one undo entry covering the whole drag. The transform gizmo in
`viewport/` does the same thing with the pointer instead of a slider.

### Audio preview

Nothing in a document sounds while authoring, for the same reason nothing
simulates: `voxel_stage` keeps audio sources, listeners and zones as data, so no
device is opened for the editor's scene. An authored source with
autoplay is inert data here.

`subsystems/audio/` owns everything audible in the editor. Its preview mixer is
a second audio world that belongs to the editor alone: it never simulates
game-triggered playback, it has an explicit mute toggle, it ducks when the game
process starts so two independent mixers do not compete, and it stops when a
document closes or the project changes. Preview playback is never serialised.

The Project panel previews an audio file or a `.audio` resource on
double-click, opens the selection-resource editor for the latter, creates new
`.audio` files from Create, and drags either into a document as an entity with
a `voxel.audio_source` already pointing at it. Audio Source, Audio Listener,
Audio Zone and Animation Player reach the Create menu the same way cameras and
lights do, from the registered component types.

`subsystems/animation/` owns the Animation panel, which docks beside the Console
and shows itself when a clip is opened. It is a timeline: a transport row, a
time ruler with a draggable playhead, and one lane per track with its keys drawn
as diamonds joined by a line. The Project panel opens a clip on double-click and
creates new ones from Create, and the Animation Player inspector opens any clip
in the component's library.

| Inserting | Does |
| --- | --- |
| **+Key** on a track row | Key that track at the playhead |
| **Key all tracks** in the toolbar | Key every track at the playhead |
| Double-click an empty lane | Key that track where you clicked |

A key takes its value from the selected entity's authored transform, so the pose
is built with the gizmo in the viewport and captured here. With nothing
selected, it samples the track's own curve instead.

| In the lane | Does |
| --- | --- |
| Click a key | Select it and move the playhead to it |
| Drag a key | Move it in time, snapped to the clip's step while Snap is on |
| Right-click a key | Delete it, or key the playhead |
| Right-click a track header | Target, interpolation, key at playhead, remove |
| Ctrl+wheel, wheel | Zoom about the pointer, pan along the clip |
| Delete | Remove the selected key |

The selected key's value is edited below the lanes: a position, a rotation in
degrees, a scale, an active flag or an event name. Every key but an event key
also carries the easing of the segment leaving it, a transition curve and which
end it eases, which is how a move is given weight without keying its middle.

Markers are edited under the lanes: name one and **Mark playhead** puts it at
the playhead, the list retimes and removes them, **Go** jumps to one, and each
is drawn as a labelled line across the timeline. A marker is what
`play_section_with_markers` addresses at runtime.

Playing or scrubbing poses the clip's entities in the preview scene so the
viewport shows the motion; the authored document is untouched and the poses are
put back when playback stops or another clip is opened. Nothing simulates on its
own: the stage never runs animation players, so an authored clip is
inert until the game runs, exactly as authored bodies and audio sources are.

### Particle effects

`subsystems/particles/` owns the Particle Effect panel, the Particle Emitter
inspector and its gizmo. The Project panel opens a `.particles` effect in the
panel on double-click, creates new ones from Create, and drags one into a
document as an entity with a `voxel.particle_emitter` already pointing at it.

The panel edits the effect in these groups: Time, Emission shape, Direction
and velocity, Animated velocity, Accelerations, Display, Turbulence, Collision,
Sub emitter and Draw. The Field group above them turns the effect into a
[field](particles.md#field-effects) of rain, snow, dust or fireflies: with it
enabled the groups that describe a simulation are hidden, Draw offers the sharp
layer and analytic shading, and the viewport shows the box of particles around
the emitter, and its splashes, live as the fields are edited; the gizmo of a
selected field emitter draws the box. A randomised parameter is a minimum and a maximum; its
`~` button opens a curve over the particle's life, where a double-click adds a
point, dragging moves one, a right-click removes one, and Rise, Fall and Bell
replace them all. Colour ramps are gradient bars edited the same way, with the
selected stop's colour and alpha below. A sub emitter's effect is dropped onto
its row from the Project panel.

Every edit is pushed into the stage's `ParticleWorld` as it happens,
so each emitter using the effect changes in the viewport before the file is
saved, and Save, Revert and Ctrl+S work as in the other asset panels. Unlike
animation and audio, particles do simulate in the editor: they write nothing
back to the scene, so the stage steps them every frame. The inspector's Restart replays an emitter and Burst
fires a whole amount at once, which is how a one-shot effect is looked at again.
The gizmo draws the emission shape, the emission direction and spread cone, and
a box around the live particles. The Light section turns an effect into a light
source, so a fire placed in a room lights it in the viewport too. The Gas section makes particles push apart and flow
like smoke, so a cloud fills the space it is released in.

### Interface canvas

`subsystems/ui/` owns both the preview and the canvas it is authored on. The
preview is a `FrameContribution` that points the stage's interface at a
letterboxed rectangle the size of the project's reference resolution inside the
Scene view and holds it inert, so an authored button is selected rather than
pressed. The canvas is the `OverlayContribution` beside it: it hit-tests
controls to select them, draws the selection with its resize and anchor handles,
snaps drags to a grid, to the other controls and to guides pulled out of its
rulers, and writes every gesture as one undo entry. `subsystems/ui/layout.rs`
holds the arithmetic (anchors to offsets, presets, snapping) with no toolkit and
no stage in it, which is what makes it testable with plain `#[test]`s. Guides
live in the per-project editor state, never in the `.ui` document. The whole
surface is described in [ui.md](ui.md#the-canvas).

## Authoring is data; triggering stays in Rust

There is no scripting layer, so game logic stays compiled Rust. The boundary is
narrower than it first appears:

- **Data**, authored in the editor: poses, timings, curves, offsets, colours,
  ranges, emitter shapes, layouts, attachment points. Everything iterated on.
- **Code**, compiled: the line that says *play this*, *spawn that*, *equip
  this*. It does not change when the data is tuned.

## Interface

The arrangement is the one editors worth imitating converge on: the hierarchy
and the inspector facing each other across the viewport, the project below the
hierarchy, output along the bottom.
The Scene view keeps no toolbar strip of its own: the tools float over the
viewport, a column at its top left and the display toggles at its bottom left,
so the view runs edge to edge. An orientation indicator in the top right shows
which way the camera faces.
The dock persists whatever the user rearranges, so this is a starting layout
rather than a fixed one, and **View, Reset Layout** restores it.

| Shortcut | Action |
| --- | --- |
| `Ctrl+N` / `Ctrl+O` / `Ctrl+S` / `Ctrl+Shift+S` / `Ctrl+W` | New scene, open, save, save as, close document |
| `Ctrl+Shift+O` | Open project |
| `Ctrl+Z` / `Ctrl+Y` | Undo, redo |
| `Ctrl+C` / `Ctrl+X` / `Ctrl+V` | Copy, cut, paste the selected nodes |
| `Ctrl+Shift+V` | Paste as a child of the selected node |
| `Ctrl+D` / `Del` | Duplicate, delete the selected nodes |
| `Ctrl+Shift+N` / `Alt+Shift+N` | Create an empty node at the root, or under the selection |
| `Ctrl+Shift+G` | Group the selection under a new empty parent |
| `F2` | Rename the selected node |
| `Q` / `W` / `E` / `R` | Select, move, rotate tool (`R` also rotates) |
| `T` | Toggle local and world space |
| `F` / `O` | Frame the selection, frame the origin |
| `Ctrl+B` / `Ctrl+F5` | Build the project, build and play |
| `F5` / `Esc` | Play the game, and stop it while it runs |

Copy, cut, duplicate and delete take whole subtrees, and every selected node,
not just the primary one. Paste puts the clipboard beside the selected node as
a sibling, keeping each pasted node's local transform, so pasting repeatedly
lays copies out flat rather than nesting them; **Paste As Child** puts it
inside instead. A duplicate is placed directly after the node it came from. Copies get new identifiers, and
references inside the copied hierarchy are remapped to the copy, so duplicating
a door twice gives two doors that each move their own panel.

Hierarchy:

| Input | Action |
| --- | --- |
| Click, `Ctrl`+click, `Shift`+click | Select, toggle one node, select the range |
| `Up` / `Down`, with `Shift` | Move the selection, extend it |
| `Left` / `Right` | Collapse, expand the selected node |
| `Alt`+click the arrow | Collapse or expand the whole subtree |
| Double-click, `F2` | Rename in place; `Enter` commits, `Esc` cancels |
| Drag **onto** a node | Reparent, preserving the global transform |
| Drag **between** two nodes | Reorder within that level, or move into it at that position |
| Drag a file from Project | Place the model or prefab at the drop position |
| `H` | Toggle the selected node's active flag |
| `Esc` | Clear the selection |

The panel's **+ Create** button, the **Add** menu and a right-click all open
the same Create menu; only the parent differs. From the button, the menu bar or
the background the new node lands at the root, and from a right-click on a row
it lands inside that row. An interface component is the one
exception, and it takes its parent from the selection wherever the menu was
opened: `creation_parent` walks up from the selected node to the nearest
entity that already carries an interface component and parents the new widget
there, falling back to the document root when there is none. Building a HUD is
therefore select the container, add a Label, and a widget never lands as a
silent sibling of the container that was selected. Adding a widget while an
instanced interface is selected is refused with a diagnostic naming it, because
an instance's contents belong to the document it points at. The menu itself is generated from the
registered component types and grouped by their category, so a camera, each
light and a game's own components appear as one-click entries that create a
named node with the component already on it, rather than an empty node to add
one to. New nodes open in rename mode.

A right-click on a row also carries the edit commands: cut, copy, paste, paste
as child, rename, duplicate, delete, select children, create empty parent, and
set as first or last sibling.

Rows carry an icon for what the node is - a sun, a bulb, a lamp, a camera, a
model, a prefab, a behaviour - and an eye on the right for the active flag; an
inactive node and everything under it is drawn greyed. A prefab instance is
named in the accent colour. Filtering flattens the tree to the matching nodes,
by name, or by component with a `t:` prefix such as `t:Light`.

Sibling order is explicit and authored: nodes carry an `order` and drag between
rows rewrites it, so a prefab instance can sit between two entities rather than
after all of them. A document saved before this reads back in its existing
order.

Project:

| Input | Action |
| --- | --- |
| Click a folder, double-click a folder row | Show its contents |
| Double-click a scene or prefab | Open it as a document |
| Double-click a model | Add it to the open document, under the selection |
| Double-click a source or text file | Open it in the desktop's editor |
| Drag onto a folder | Move the file, keeping its identity |
| Right-click | Open, rename, duplicate, delete, show in Explorer |
| **Create** | Folder, scene, prefab, or a Rust behaviour |

**Create, Behaviour** writes a `Behavior` implementation into the project's
`src/behaviors`, lists it in `src/behaviors/mod.rs`, opens it in the desktop's
editor, and runs `cargo build`. The build re-exports the schema, so the new
component appears in **Add Component** when it finishes. The editor never edits
Rust text itself.

Viewport navigation:

| Input | Action |
| --- | --- |
| Middle-drag | Orbit around the pivot |
| `Shift`+middle-drag | Pan |
| `Ctrl`+middle-drag | Zoom |
| Wheel | Zoom |
| Right-drag | Look around from where the camera stands |
| `WASD` / `QE` while right-drag is held | Fly forward, back, left, right, down, up |
| `Shift` / `Alt` while flying | Fly three times faster, three times slower |
| Wheel while right-drag is held | Set the fly speed |
| Left-click, `Ctrl`+left-click | Pick, add to the selection |

The display scale is read from the window and can be overridden in the editor's
settings together with the font size and the accent colour; the toolkit lays
out in logical pixels and applies the scale when it writes vertices.

Icons are glyphs, not images. The interface font is Inter and the icon font is
[Lucide](https://lucide.dev), both embedded in `voxel_gui` with their licences
(`crates/voxel_gui/assets/`), so an icon is drawn by writing its constant from
`voxel_gui::icons` in line with text and scales with the display scale on its
own. `app/icons.rs` maps the editor's own concepts (a light, a model, a prefab)
to those glyphs.

## Known gaps

**One preview stage.** Live documents own voxel grids and their GPU residency,
so only the current document is realized into the stage. Switching documents
realizes the other one again.

**Hosting the game needs X11 or Windows.** The Game tab parks the game's own
window over its area. Under Wayland without XWayland the game still runs and its
output is still captured, but its window opens beside the editor.

## Inspector

The inspector shows the selected entity's identity, its transform, then one
section per component. **Add Component** lists the registered types and
disables the ones that are already there or that conflict; adding a type pulls
in its missing prerequisites as one undo entry. Removing a component that
others require is blocked and names them, and **Remove with Dependents**
removes the validated closure in one entry.

A component's header carries its foldout, a checkbox for the component's own
`enabled` flag, its type icon and name, and its menu. A disabled component
keeps its values and its place; it is the record's flag, not a deletion.

| Header command | Effect |
| --- | --- |
| Reset | Puts every property back to its type's default, keeping the component's identifier so references to it survive. |
| Remove Component, Remove with Dependents | As above. |
| Move Up, Move Down | Reorder within the entity. Dragging a header onto another does the same. |
| Copy Component | Takes the component's values. |
| Paste Component Values | Writes them into another component **of the same type**; a mismatch is refused and says so rather than half-applying. |

Component order is the order of the entity's own component list, so reordering
needs no new data and is saved with the document.

A component whose type has no schema - because the game has not been built, or
its type was renamed - is shown as unavailable with its property keys. Its data
is preserved across a save and never deleted.

A prefab instance shows its placement and its overrides: the source prefab's
properties with the instance's own values on top. An overridden property is
marked with a leading asterisk and is revertible from its context menu. Overrides whose target no longer exists, or whose type changed,
stay visible as diagnostics until they are repaired or removed.

## Manual check

Build and run with `make run`, then open a project directory: any folder with
a `project.voxel` file beside its `.vox` models, `.prefab` hierarchies and
`.scene` levels. The editor opens with the hierarchy and the project on the
left, the inspector on the right, the console, animation and profiler tabs
along the bottom and the viewport between them.

The project panel browses every file in the project's folders, not only
assets. Double-click a model to add an entity with a voxel model component,
double-click a scene or prefab to open it, and use Create to add a folder, a
scene, a prefab or a Rust behaviour. Drag hierarchy nodes to reparent them, and
drag the gizmo axes to move and rotate the selection, watching the change land
in the viewport as it is dragged. Add Component adds a light, a camera, voxel
physics or a game behaviour, pulling in its prerequisites as one undo entry.
Ctrl+Z undoes a whole drag, not a frame of it, and the tab title's asterisk
clears on save. Editing a `.vox` file in another program reloads it without
switching windows.

Nothing simulates while authoring: a dynamic voxel body stays where it is
placed, an authored audio source makes no sound and a clip moves entities only
when the Animation panel scrubs it. Preview playback in the inspector and the
Project panel is the editor's own mixer. Particles are the exception: a
`voxel.particle_emitter` previews live and follows edits in the Particle Effect
panel. Game behaviours are inert data; no game code runs in the editor.

Play saves the selected scene and any dirty prefabs, then launches the
project's `game_executable` in the asset root with `--scene <path>`, its output
drained into the console. A cancelled or failed save cancels Play. Build and
Play builds the project, re-exports its schema through
`--voxel-export-schema` and launches; plain Play refuses when the exported
schema does not match the built executable. On Windows, and on Linux under
X11, the game's window is parked over the Game tab: it keeps its own
swapchain, a crash there leaves the editor and its unsaved work intact, and
switching to the Scene tab hides it without stopping it, with no flicker. Stop
ends the process and the console reports its exit code.

**Project, Publish Game...** opens the Publish dialog: the folder the game goes
into, its name and version, the scene it starts in, which scenes it ships, the
files and folders to ship although no scene refers to them, and whether to ship
the debug build. **Publish** stores the name, version, scenes and included
paths in `project.voxel` and the folder in the project's editor state, builds
the project, and writes the game there: the executable named after the
project, a `project.voxel` and `assets.pak`, which holds the checked scenes
and everything they refer to. The result runs on its own, with no editor and
from any directory. It publishes the documents as they are on disk, so save
first. The console reports where it went, what a scene referred to that the
project does not have, or why the folder was refused; see
[Publishing](api/project.md#publishing).

Resize the window repeatedly, minimize and restore it, Alt-Tab away and back,
then close it. The process must exit cleanly with no wgpu validation errors.

See also: [Authoring model](authoring.md), [Architecture](architecture.md),
[Entity document](api/authoring/entity-document.md),
[Desktop](api/desktop.md), [Process](api/process.md).
