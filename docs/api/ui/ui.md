# Ui

```rust
use voxel_engine::ui::kind::{ProgressData, RangeData};
use voxel_engine::ui::{FillMode, Handle as Node, Kind, Vec2, World};
```

A scene's interface is one `voxel_ui` control tree: one `World` holding every
control and theme, one interface inside it with a root control, the fallback
theme, and the focus, hover and popup state that routing needs. The
[`Scene`](../scene/scene.md) owns it as a `StageUi`, the way it owns the physics
and audio worlds: `scene.ui()` and `scene.ui_mut()`. A game reaches the scene
through `AppContext::scene`. Controls attached to entities live in that same
tree, so an authored `.ui` document and a tree built in code share one
interface.

Every control is named by a generational `Node` handle (a `voxel_slot::Handle`),
so a handle to a removed control answers `None` or does nothing and a game can
keep one without it dangling. All operations are methods on `World`, which
`StageUi::world()` and `world_mut()` give out.

```rust
fn start(&mut self, context: &mut AppContext<'_>) -> EngineResult {
    let ui = context.scene.ui_mut();
    let root = ui.root();
    let world = ui.world_mut();
    let bar = world.create_control_of(Kind::ProgressBar(ProgressData {
        range: RangeData::default(),
        fill: FillMode::BeginToEnd,
        show_percentage: false,
    }));
    world.add_child(root, bar);
    world.set_anchors_preset(bar, 0, false);
    world.set_offsets_preset(bar, 0, 16.0);
    world.set_custom_minimum(bar, Vec2::new(240.0, 18.0));
    self.health = bar;
    Ok(())
}

fn update(&mut self, context: &mut AppContext<'_>, _frame: &FrameInfo) -> EngineResult {
    context
        .scene
        .ui_mut()
        .world_mut()
        .range_set_value(self.health, f64::from(self.player_health()));
    Ok(())
}
```

Most games author the tree as a `.ui` document and look controls up by name
with `World::find(root, b"health")`, which keeps this code to the updates.

`root()` is an ignoring control sized to the viewport every frame; everything a
game adds lives under it. `create_control_of(kind)` makes a control that is not
placed anywhere; `add_child(parent, child)` places it. `create_control(code,
vertical)` makes one by kind code and, for a scroll container, also its two
bars, named `horizontal_scroll` and `vertical_scroll`. A component record
becomes a control with `StageUi::attach(entity, component)` followed by
`apply_record`, which the scene's component adapter does.

The engine drives these per frame, in this order:

| Call | When | Effect |
| --- | --- | --- |
| `process_event(interface, &event)` | before `App::update` | routes each queued input event, then `finish_events` updates `wants_mouse` and `wants_keyboard` |
| `update_ui(interface)` | after the application and behaviour updates | fits the root to the viewport and re-lays out if anything is dirty |
| `draw_ui(interface)` | inside the interface frame | records the tree as draw data |

The engine then hands the recorded draw data to the renderer's interface pass.
Events are therefore routed before game code for the frame, and layout sees
whatever that game code changed. `update_ui` re-sizes the root every frame but
only re-lays out when `queue_layout` has been called, which every geometry,
theme and minimum-size change does for you.

`UiState::wants_mouse` and `wants_keyboard` (read through `world.ui(interface)`)
report whether the interface consumed the pointer or holds keyboard focus. The
engine uses them to keep game input from firing under an open menu, and to start
and stop platform text input.

`StageUi::set_viewport_rect` places the root somewhere other than the whole
window; the engine sets it from the window size. The editor uses it to confine
an authored interface to its Scene panel.

`StageUi::set_interactive(false)` makes the interface inert: events are dropped,
hover and focus are released, and `wants_mouse` and `wants_keyboard` stay false.
The editor sets it while a document is being authored, so clicking an authored
button selects it rather than pressing it.

`StageUi::enable_drawing(font)` gives the interface a recording painter with a
font of its own, normally `voxel_ui::drawlist::find_system_font()`. Without it
text is measured by fixed ratios and nothing is recorded for a renderer, which
is what makes layout testable without a window or a graphics device. With it the
tree is measured through the font and `StageUi::draw` records vertices, indices
and commands; `draw_list()` returns the recording, one run per clip rectangle
and texture.

`StageUi::create_image(width, height, pixels)` makes an image from RGBA bytes,
row by row from the top, and returns the number a texture rectangle or the icon
of a button names it by; zero, which names no image, when an extent is zero or
the bytes are not four for every pixel. The engine hands the image to the
renderer with the next frame through `take_images()`, which gives up the
`UiImage`s made since the last call. Colours are sampled as they are, with no
conversion, as the colours of the theme are.

Focus moves through `set_focus(interface, Option<Node>)`, `grab_focus`,
`release_focus`, `focus_next`, `focus_previous` and `focus_direction`. Tab and
shift+Tab walk the tree in order; arrow keys take the nearest control in that
direction unless the control's `focus_neighbor` names one.

`open_popup(interface, popup, position)` and `close_popup` manage a popup, and
`close_all_popups` closes the stack. Popups hit-test and draw above the rest of
the tree, newest last, and a click outside one closes it when its
`close_on_outside_click` property allows.

`control_at(interface, position)` hit-tests a point, `has_focus(node)` and
`global_rect(node)` read a control back, and `UiState` carries `hovered`,
`key_focus`, `popups`, `viewport`, `interactive` and `theme`.

## Event

`Event` is one flat struct rather than a hierarchy, with `kind` holding an
`EventKind` index: `MouseMotion`, `MouseButton`, `MouseWheel`, `Key` and `Text`
(`event.kind()` reads it back). `position` is in viewport coordinates and `local`
is filled in per control during delivery, so a handler never converts coordinates
itself. `button` and `key` use the numbering of the engine's `MouseButton` and
`Key` from [input](../input.md); `voxel_ui::event::key` names the keys controls
react to and `MOUSE_LEFT` the primary button.

## Notes

A control never calls back into game code. What happens to one while a call runs
(a button pressed, a value changed, a control resized, focus moved) is recorded
as a `Note { node, kind, value, index, text }` in the order the events happened.
`NoteKind` is `Pressed`, `Toggled`, `ValueChanged`, `TextChanged`,
`TextSubmitted`, `TabChanged`, `PopupClosed`, `ItemSelected`, `Resized`,
`FocusEntered`, `FocusExited`, `MouseEntered`, `MouseExited` and `Destroyed`. A
game reads them with `peek_notes(limit)` and drops what it handled with
`discard_notes(count)`; `pending_notes()` says how many wait. Notes accumulate
until discarded. Reading them happens outside the tree's own calls, so a game
may call back into it freely while handling one.
