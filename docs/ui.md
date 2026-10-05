# User interface

The engine draws one retained control tree over the rendered scene. It is the
same machinery whether a game wants a crosshair and a health bar or a full
options menu, and it is independent of the editor: the editor's panels are
built with `voxel_gui`, its own toolkit, while a game's interface is built from
`voxel::ui` controls.

The public API is under [`docs/api/ui`](api/ui/). This page is how the pieces
fit together.

## Game UI and editor UI

Two toolkits share one interface pass, and they are not merged.

| Crate | Is for | Shape |
| --- | --- | --- |
| `voxel_ui` | A game's interface and the preview of an interface document | A retained control tree in an arena, owned by the scene, built in code or authored as a `.ui` document |
| `voxel_gui` | The editor's panels, menus, dock and dialogs | An element tree rebuilt every frame from the editor's state, generic over a message type, with the dock, text editing and the editor controls |

`voxel_gui` depends on `voxel_ui` for its draw list, glyph atlas and TrueType
reader, and on `voxel_window` for plain-data events. `voxel_ui` knows nothing of
`voxel_gui`, and a game never links it. The editor uses `voxel_ui` for one
thing, the interface document being authored, which `voxel_stage` realizes into
a control tree and the Scene view draws inside a letterboxed rectangle. A
reusable editor control belongs in `voxel_gui`, and a control a game could use
belongs here; neither grows the other's widgets.

## The tree

`Ui` owns a root control sized to the viewport every frame. Everything else is a
control under it, named by a [`Node`](api/ui/ui-node.md) handle; a control is
removed, with its subtree, by `Node::destroy`, and no handle can dangle.

```cpp
void start(const voxel::AppContext& context) override {
    const voxel::ui::Node margin =
        context.ui.add(voxel::ui::Kind::MarginContainer);
    margin.set_anchors_and_offsets_preset(voxel::ui::LayoutPreset::FullRect);
    margin.add_constant_override("margin_left", 24.0F);
    margin.add_constant_override("margin_bottom", 24.0F);

    const voxel::ui::Node column = margin.add(voxel::ui::Kind::VBoxContainer);
    column.set_v_size_flags(voxel::ui::SizeFlags::ShrinkEnd);

    health_ = column.add(voxel::ui::Kind::ProgressBar);
    health_.set_custom_minimum_size({240.0F, 18.0F});
    ammo_ = column.add(voxel::ui::Kind::Label);
}
```

The game keeps the handles to the controls it updates and writes to them from
`update`. Nothing is rebuilt per frame.

## Where it lives

The control tree is the Rust crate `crates/voxel_ui`. Every control of every
interface sits in one arena there and is named by a generational handle, and the
layout, theme lookup, widget behaviour, input routing and drawing all run in
Rust. The C++ side is only the binding a C++ game or the engine calls it
through: `Node` is a copyable handle to a control, `Ui` and `Theme` are handles
to an interface and a theme, and `ui/ui_native.hpp` is the one boundary, a single
`voxel_ui_call` that takes an operation and a request.

Nothing in the tree is a C++ type, and a control is not subclassed: a kind of
control is one the engine provides, and a game customises one with properties,
themes, overrides and callbacks. What happens to a control while a call runs (a
button pressed, a value changed, a control resized, focus moved) waits in the
tree as a notification, and the bridge raises the matching callback once the call
has returned, in the order the events happened. A callback therefore never runs
inside the tree, and may call back into it.

Drawing is Rust too. The tree records vertices, indices and commands into a draw
list with a glyph atlas rasterised from a TrueType font by the crate itself, and
`Ui::present` hands the result to the renderer's interface pass.

## Layout

Two rules cover everything.

A free-standing control is placed by an anchor and an offset per side. The
anchor is a fraction of the parent rectangle and the offset is pixels on top of
it, so `edge = offset + anchor * parent_size`. That one expression is the whole
solver, and it is why a control anchored to the bottom-right stays there
through every resize without a resize handler. `LayoutPreset` writes the common
anchor and offset sets.

A control inside a [container](api/ui/ui-node.md) is placed by the
container, and its anchors are ignored. `SizeFlags` says what it does with the
slot it is given: fill it, expand into the leftover space in proportion to
`stretch_ratio`, or sit at its minimum size against one end.

Minimum sizes flow the other way. Each control measures what it holds,
containers sum or max their children's, and the result is cached until
`update_minimum_size` invalidates it up the chain. Changing a label's text
therefore resizes the box that holds it.

Layout runs once per frame in `Ui::update`, and only when something marked it
dirty. The engine keeps a
single dirty flag and one ordered pass, which is deterministic and needs no
queue.

## Drawing

`Ui::draw` walks the tree in order and each kind of control draws itself in its
own coordinates; the walk translates by each control's position as it descends.
Nothing is retained between frames: the tree is the retained state, and the draw
data is rebuilt from it. `Ui::present` hands it to the renderer, whose interface
pass replays it through `ui.wgsl` in the overlay pass: one pipeline, alpha
blended, scissor per command. The editor's `voxel_gui` is a separate toolkit that
writes the same vertex layout into a `voxel_ui` draw list, so the one pass draws
both; the editor's panels are drawn in that pass over everything else.

Rounded rectangles and their borders are not tessellated. The vertex carries the
rectangle's centre, half extents, four corner radii (top left, top right, bottom
right, bottom left), stroke width and border colour, and the fragment shader
evaluates a rounded-box signed distance field and antialiases it with `fwidth`.
That is why corners stay clean at any size and why a border costs the same four
vertices as a fill. A rounded fill with a stroke width above zero draws its
border inside the edge in the border colour in the same quad; the game's
painter, which has one radius per rectangle, writes it into all four corners.

Text is TrueType. The crate reads the font itself (the character map, the
outlines, the metrics and the kerning), rasterises glyphs on demand into a
growing RGBA atlas keyed by code point and size, and measures and draws from the
same cache, so layout and drawing never disagree. The engine loads a system font
when it enables drawing and falls back to fixed metrics when it finds none. A
`Ui` that never enabled drawing measures with fixed metrics and records nothing,
so layout, theming and input routing are testable headlessly.

## Theming

A widget never names a colour. It asks for `theme_stylebox("normal")` or
`theme_color("font_color")`, and the lookup walks the control's own overrides,
then each ancestor carrying a [`Theme`](api/ui/ui-theme.md), then the `Ui`
fallback. At each theme the control's type chain is tried: an optional type
variation first, then its class names, each following the theme's type-base
chain.

That is what lets one theme restyle every button in a game, a subtree carry its
own theme, and a single control deviate with an override — without a widget
knowing any of it happened.

`StyleBox` is the drawable: a flat rounded rectangle, a nine-patch texture, or
a rule. Its `content_margins` are the padding a widget lays out inside and
contribute to the widget's minimum size, so padding comes from the theme rather
than from the layout code.

## Input

Events arrive translated from the platform, are queued through
`Ui::push_event`, and are routed in `Ui::process_events` before the game's
`update`. So a button's callback has already run by the time game code looks at
the world for that frame.

Routing hit-tests the tree back to front, skipping anything with
`MouseFilter::Ignore` and anything outside a clipping ancestor, then delivers
the event up the ancestor chain from the control it hit. Delivery stops at the
first handler that returns true or the first `MouseFilter::Stop`. Decorative
controls — labels, texture rectangles, progress bars — ignore the pointer by
default, so they never eat a click meant for the world.

While a mouse button is held, motion goes to the control that was pressed
rather than the one under the pointer, which is what makes a drag off a slider
keep working.

Keyboard events go to the focused control and bubble the same way. What nothing
handles becomes navigation: tab and shift+tab walk the focusable controls in
tree order, and the arrow keys take the nearest control in that direction
unless `set_focus_neighbor` names one.

`Ui::wants_mouse` and `Ui::wants_keyboard` tell the engine to hold game input
back and to start or stop platform text input, so a focused text field does not
also drive the player.

## Popups

A popup is top level, so its parent neither positions nor draws it. The
`Ui` keeps a stack of open popups, lays each out at its own minimum size, and
draws and hit-tests them above the rest of the tree. A click outside closes the
ones that allow it, and escape closes the newest. The popup stays a child of
the control that owns it, which keeps its theme lookup and its lifetime where
they belong.

## Authored interfaces

An interface can also be authored rather than written. A `.ui` document is an
entity document like a `.scene` or a `.prefab`: entities carry component
records, keep persistent `Guid`s, and are realized through registered adapters.
The [authoring contracts](authoring.md) are the same ones every other
subsystem follows, so the hierarchy, the inspector, undo, prefabs and the
`voxel` command work on it without any interface-specific code.

Every widget is one component in the `Interface` category — `voxel.ui_panel`,
`voxel.ui_label`, `voxel.ui_button`, `voxel.ui_box_container` and the rest —
and they conflict with each other, because an entity is one control. Each
carries the layout properties as well as its own: the anchors preset, the four
anchors and offsets, the minimum size, the size flags, visibility, the mouse
filter, the focus mode, the modulate colour and the theme variation.

Entity parentage is control parentage. `Scene::attach_ui_node` parks a
control under the interface root when its adapter creates it, and
`Scene::resolve_ui_hierarchy` re-parents each one under its nearest ancestor
entity that has a control. That pass is shared and carries no per-component
switches; a new widget is one kind of control in the Rust crate and one component type, and the one adapter every ui component shares applies the record's properties through `Ui::apply_record`.

A `.ui` is placed into a scene the way a prefab is: as an instance.

```sh
voxel entity create scenes/main.scene --asset ui/hud.ui --name Hud
```

It becomes a node in the scene's hierarchy, selectable and nameable like any
other, and `realize_scene` brings it up with the level. So the interface is
part of the scene: the game gets it from loading the scene and needs no loading
code, and the editor previews it over the Scene panel, inside a rectangle the size of
the project's `viewport_width` by `viewport_height`, letterboxed and outlined
so an interface is authored against the resolution the game runs at rather
than whatever shape the panel happens to be. Delete the node and the
interface goes with it. An instance's transform is inert — controls are placed
by anchors and containers, not by entity transforms.

A game that wants an interface outside a scene — a main menu, a loading
screen — realizes one by hand instead:

```cpp
const voxel::UiAsset asset = voxel::load_ui(context.assets.root() / "menu.ui");
const voxel::RealizeInput input{context.scene, context.assets,
                                voxel::component_registry()};
realize_document(input, asset.content, voxel::RealizeConfig{"Menu"});
```

Either way the game binds to it by name and writes to it each frame:

```cpp
speed_ = context.ui.root().find("Speed");
```

Adapters copy the entity's name onto its control, so the name in the hierarchy
is the name game code looks up. Destroying the realization detaches the
controls with the entities.

In the editor, **Create, Interface** makes one and double-clicking it opens it.
The interface subsystem confines the preview to the Scene panel with
`Ui::set_viewport_rect` and holds it inert with `Ui::set_interactive(false)`,
so an authored button is selected rather than pressed. From the command line,
`voxel ui new hud.ui` creates one and the ordinary `entity` and `component`
verbs edit it.

## The canvas

The preview is also the canvas the interface is authored on. It is the
interface subsystem's 2D overlay: a
[contribution](editor.md#contribution-interfaces) that draws over the Scene
panel and takes the pointer before the 3D gizmo and the 3D pick do.

Clicking a control selects its entity, and selecting an entity in the
hierarchy outlines its control. Of the controls under the pointer the hit test
takes the smallest, and the topmost of those when two are the same size, so a
label inside a container selects the label, and a full-rect container spanning
the whole interface never swallows a click meant for the widget drawn beneath
it. Clicking where only that container lies still selects it.

Once a control is selected, a press inside its rectangle starts a drag. The
exception is a press over one of its own descendants, which selects the
descendant instead — that is what makes a container and the widgets inside it
both reachable. A control that merely overlaps the selection is not a
descendant and does not interrupt the drag.

The selected control carries eight resize handles and four anchor handles. A
drag on the body moves it, a drag on an edge or corner resizes it, and a drag
on an anchor handle moves that one anchor while the rectangle stays where it
is. Each gesture writes `offset_left`, `offset_top`, `offset_right` and
`offset_bottom` — and the matching anchor — through the command system as one
undo entry for the whole drag, previewing the change on the live control as it
is dragged. Escape cancels a drag and puts the control back.

A gesture moves offsets by the pointer's travel rather than rewriting them
from the rectangle on screen, so a drag never changes a size it was not
dragging: a label grown to fit its text, or a child sized by its container,
keeps the size it was authored with. A press that does not travel far enough
to be a drag writes nothing at all, so clicking a control to select it leaves
the document untouched.

A control laid out by a [container](api/ui/ui-node.md) is not dragged:
the container owns the rectangle, so moving it would be undone by the next
layout. The canvas says so rather than pretending, and the control is still
selected, outlined and resizable through the container's own properties.

The **Preset** menu applies any of the sixteen `LayoutPreset` values, writing
the preset, the four anchors and the four offsets as one undo entry, so the
preset the inspector shows and the rectangle the canvas draws never disagree.

Drags snap to a configurable grid, to the other controls' edges and centres,
and to the reference rectangle's edges, centre and safe margins, drawing the
alignment line that caught. Rulers along the top and left read in the
project's reference resolution, and a guide is pulled out of either ruler and
dropped back onto it to delete. Guides are per-project editor state in
`<project>/.voxel-editor/`, never part of the `.ui` document.

**Add Widget** creates the entity and its interface component in one action
and one undo entry, under the selected interface entity — select a container,
add a Label — and under the document root when nothing interface-shaped is
selected. The same rule governs the Create menu, so a widget never lands as a
silent sibling of the thing that was selected.

An interface instanced into a `.scene` is a reference, the way a prefab is: it
is selected and named in the scene, but its contents are not edited there and
a widget cannot be added to it. The canvas offers **Open Interface** on the
instance instead, which opens the `.ui` document the instance points at.

Nothing about the runtime changes: an authored tree and a tree built in code
are the same controls in the same `Ui`, laid out, themed and routed the same
way.
