# Task: a canvas editor for `voxel::ui`

You are working in the voxel engine repository. **Read `AGENTS.md` first** — it
holds the rules for changing this repository, and they are enforced
(`make lint` treats clang-tidy findings as errors, and the codebase carries no
comments).

## What already exists

A retained user interface system, `voxel::ui`, is complete at the data and
runtime level:

- `engine/include/voxel/ui*.hpp` and `engine/ui/` — `Control`, anchors and
  offsets, containers, theme and styleboxes, the widget set (Panel, Label,
  Button, CheckBox, ProgressBar, Slider, LineEdit, ScrollContainer,
  TabContainer, Popup, PopupMenu), focus and input routing.
- `engine/ui/draw_list.cpp`, `engine/renderer/ui_renderer_vulkan.cpp`,
  `engine/shaders/ui.vert.hlsl`, `ui.frag.hlsl` — the engine's own 2D pass.
  Dear ImGui is not involved in drawing a game's interface.
- `engine/scene/ui_component_adapters.cpp` — fourteen `Interface` component
  types, one per widget, each carrying the layout properties (anchors preset,
  four anchors and offsets, minimum size, size flags, visibility, mouse filter,
  focus mode, modulate, theme variation). An entity carries exactly one; they
  conflict with each other.
- `.ui` documents are entity documents like `.scene` and `.prefab`.
  `Scene::attach_ui_control` and `Scene::resolve_ui_hierarchy` make entity
  parentage into control parentage. A `.ui` instances into a scene the way a
  prefab does.
- `editor/src/subsystems/ui/ui_preview.cpp` — a `FrameContribution` that points
  the scene's `Ui` at a letterboxed rectangle the size of the project's
  `viewport_width` by `viewport_height` inside the Scene panel, outlines it,
  and holds the interface inert with `Ui::set_interactive(false)`.

Read `docs/ui.md` for how the whole thing fits together, and `docs/api/ui/` for
the public API.

## What does not exist, and is the job

**There is no canvas editor.** The preview is a picture: it cannot be clicked,
dragged or manipulated in any way. Authoring an interface today means typing
numbers into the inspector or running `voxel component set` from the command
line. That is the gap to close.

### 1. Selection and direct manipulation

- Clicking a control in the Scene panel preview selects its entity, and
  selecting an entity in the hierarchy highlights its control in the preview.
  Selection lives in `authoring/src/document/selection.hpp`; the viewport's 3D
  picking in `editor/src/viewport/picking.cpp` is the model to follow, but this
  is a 2D hit test against the rectangles `Scene::find_ui_control` gives you.
- Drag the selected control to move it. A control laid out by a container must
  not be draggable — the container owns its rectangle; say so in the interface
  rather than moving it and having the change vanish on the next layout.
- Resize handles on the eight edges and corners.
- Every drag writes through the existing command system as **one** undo entry
  for the whole gesture, the way the 3D transform gizmo does
  (`editor/src/viewport/transform_gizmo.cpp`). It edits the component's
  `offset_left` / `offset_top` / `offset_right` / `offset_bottom`, and the four
  anchors when the anchor handles are dragged.

### 2. Anchors

- Draw the control's anchor points as handles, draggable independently of the
  rectangle, the way Godot's canvas editor does.
- A preset picker: the sixteen `LayoutPreset` values, applied as a single undo
  entry that writes both the anchors and the offsets.

### 3. Snapping, rulers and guides

- A grid with a configurable step, snapping drags and resizes to it,
  toggleable.
- Snapping to other controls' edges and centres, and to the preview
  rectangle's edges, centre and safe margins, drawing the alignment line while
  it is active.
- Rulers along the top and left of the preview rectangle, in the project's
  reference resolution coordinates.
- Draggable guides pulled out of the rulers, persisted in the per-project
  editor state (`<project>/.voxel-editor/`, which is not committed — see the
  rule in `AGENTS.md`), never in the `.ui` document itself.

### 4. Creating widgets, and the parenting bug

**This is a reported defect, and the most important part of the task.** When a
user adds an interface component, the new entity does not end up where they
expect in the hierarchy. It must:

- Become a child of the currently selected interface entity when one is
  selected, so that building a HUD is "select the container, add a Label".
- Fall back to the document root when nothing is selected.
- Never silently land as a sibling of the thing the user had selected.

Add a creation path that suits interfaces: a menu that adds the entity and its
interface component in one action and one undo entry, rather than Create →
Entity followed by Add Component. **Reproduce the defect first, from the
editor, and write down what it actually does before changing anything.**

Note that an interface instanced into a `.scene` is a reference, like a prefab:
its contents cannot be edited in place, and widgets cannot be added to it from
the scene. If that is what the user is hitting, the answer may be an "open this
interface" affordance on the instance rather than a change to parenting. Work
out which, and say so.

## Constraints

- `AGENTS.md` is binding. In particular: **no comments in code**, the editor
  layering (`panels -> viewport -> preview -> commands -> document`), and
  "adding support for a new engine subsystem in the editor means adding one
  folder under `editor/src/subsystems/` and registering it in
  `register_builtin_subsystems`. It never means editing `viewport/` or
  `document/`; when it does, the contribution interfaces are wrong." This task
  probably does need a new contribution interface for 2D overlays and picking —
  add it deliberately and document why.
- Panels never mutate the document directly; they issue commands.
- `document/` and `preview/` stay headless and testable, and live in
  `authoring/`.
- Update `docs/ui.md` and `docs/editor.md` in the same change, and any
  `docs/api` page whose public header you touch.

## Verifying

Do not sit in the editor. It takes a screenshot flag:

```sh
./build/editor/voxel_editor <project-path> --screenshot /tmp/shot.png --after 180
```

`/home/jdaddy/Documents/voxel/render_bk` is a working project with a HUD:
`ui/hud.ui`, instanced into `scenes/main.scene` as the node `Hud`, built by
`tools/build_hud.py`. The editor's open documents live in
`<project>/.voxel-editor/state.ini` (`open_documents` is `|`-separated), which
is disposable state you may edit to put a document in front of the camera —
restore it afterwards.

Then:

```sh
make build && ctest --test-dir build/editor --output-on-failure
make build TARGET=cli && ctest --test-dir build/cli --output-on-failure
make lint
```

Twelve engine checks and two CLI checks already fail on `main`
(`test_project`, `test_voxel_destruction`, `test_scene_debug`,
`test_mutations`). Confirm the count is unchanged rather than assuming.

Put headless tests for anything testable — snapping arithmetic, anchor
manipulation, the parenting rule — in `editor/tests/` or `engine/tests/`, and
keep them runnable without a window or a graphics device.
