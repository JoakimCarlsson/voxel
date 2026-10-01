# Ui

```cpp
#include <voxel/ui.hpp>
```

`Ui` owns one control tree, the theme it falls back to, the canvas it draws
through, and the focus, hover and popup state that routing needs. The
[`Scene`](../scene/scene.md) owns one, the way it owns the physics and audio
worlds, and the engine hands it to the game as `AppContext::ui`. Controls
attached to entities live in that same tree, so an authored `.ui` document and
a tree built in code share one interface.

```cpp
void start(const voxel::AppContext& context) override {
    auto& bar = context.ui.add<voxel::ui::ProgressBar>();
    bar.set_anchors_and_offsets_preset(voxel::ui::LayoutPreset::TopLeft, 16.0F);
    bar.set_custom_minimum_size({240.0F, 18.0F});
    health_ = &bar;
}

void update(const voxel::AppContext&, const voxel::FrameInfo&) override {
    health_->set_value(player_health());
}
```

`root()` is an ignoring control sized to the viewport every frame; everything a
game adds lives under it. `add<T>` forwards to `root().add<T>`.

The engine drives four calls per frame, in this order:

| Call | When | Effect |
| --- | --- | --- |
| `push_event` | during event polling | queues a translated input event |
| `process_events` | before `App::update` | routes the queue, fires callbacks |
| `update` | after `App::update` | resolves layout if anything is dirty |
| `draw` | inside the user interface frame | walks the tree and emits draw calls |

Callbacks therefore run before game code for the frame, and layout sees whatever
that game code changed. `update` re-sizes the root every frame but only re-lays
out when `queue_layout` has been called, which every geometry, theme and
minimum-size change does for you.

`wants_mouse` and `wants_keyboard` report whether the interface consumed the
pointer or holds keyboard focus. The engine uses them to keep game input from
firing under an open menu, and to start and stop platform text input.

`set_viewport_rect` places the root somewhere other than the whole window, and
`set_viewport_size` is the common case with the origin at zero. The editor uses
the rect form to confine an authored interface to its Scene panel.

`set_interactive(false)` makes the interface inert: queued events are dropped,
hover and focus are released, and `wants_mouse` and `wants_keyboard` stay
false. The editor sets it while a document is being authored, so clicking an
authored button selects it rather than pressing it.

`set_canvas` selects the backend. A `Ui` with no canvas measures text through
`NullCanvas`, which is what makes layout testable without a window or a
graphics device.

Focus moves through `set_focus`, `focus_next`, `focus_previous` and
`focus_direction`. Tab and shift+Tab walk the tree in order; arrow keys take
the nearest control in that direction unless `Control::set_focus_neighbor`
names one.

`open_popup`, `close_popup` and `close_all_popups` manage the popup stack.
Popups hit-test and draw above the rest of the tree, newest last, and a click
outside one closes it when `Popup::set_close_on_outside_click` allows.

`focused()` and `hovered()` return the control holding keyboard focus and the one
under the pointer, `control_at(position)` hit-tests a point, `has_open_popup()`
reports the popup stack, and `canvas()`, `theme()`, `viewport_size()`,
`viewport_rect()` and `interactive()` read back what was set.

`forget` clears hover, focus and popup pointers into a control and its
descendants. Removing, hiding or destroying a control calls it, so no stale
pointer survives a tree edit.

## Event

`Event` is one flat struct rather than a hierarchy, tagged by `EventKind`:
`MouseMotion`, `MouseButton`, `MouseWheel`, `Key` and `Text`. `position` is in
viewport coordinates and `local` is filled in per control during delivery, so
a handler never converts coordinates itself. Keys and buttons reuse
`voxel::Key` and `voxel::MouseButton` from [input](../input.md).
