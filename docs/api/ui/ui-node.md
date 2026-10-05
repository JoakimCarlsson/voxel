# Node

```cpp
#include <voxel/ui_node.hpp>
```

A `Node` is a control of an interface. The control, its state and its behaviour
live in the Rust control tree (the `voxel_ui` crate); a `Node` is a copyable
handle that names it. A handle to a control that was removed answers with
defaults and changes nothing, so a game can keep one without it dangling.

```cpp
const voxel::ui::Node panel = ui.add(voxel::ui::Kind::PanelContainer);
panel.set_anchors_and_offsets_preset(voxel::ui::LayoutPreset::BottomWide);
panel.set_custom_minimum_size({0.0F, 96.0F});

const voxel::ui::Node quit = panel.add(voxel::ui::Kind::Button);
quit.set_text("Quit");
quit.on_pressed([this] { voxel::request_quit(); });
```

A control is removed with `destroy`, with everything under it; there is no
ownership to hand back. `set_parent` moves a control with its subtree, `parent`,
`children` and `find` walk the tree, and `set_name` names a control for `find`.

## Kinds

`Kind` names the controls the engine provides: `Control`, `Panel`, `Label`,
`TextureRect`, `Button`, `CheckBox`, `ProgressBar`, `Slider`, `LineEdit`,
`BoxContainer`, `VBoxContainer`, `HBoxContainer`, `MarginContainer`,
`CenterContainer`, `PanelContainer`, `GridContainer`, `ScrollContainer`,
`TabContainer`, `Popup` and `PopupMenu`. They are not extended by subclassing; a
game customises one with properties, themes, overrides and callbacks. A
`ScrollContainer` comes with its two scroll bars, named `horizontal_scroll` and
`vertical_scroll`.

## Position and size

Each side carries an anchor and an offset. The anchor is a fraction of the parent
rectangle; the offset is pixels added to it:

```
edge = offset[side] + anchor[side] * parent_size[axis]
```

That single expression is the whole solver. `LayoutPreset` writes anchor and
offset sets for the common cases, and `set_anchors_and_offsets_preset` applies
both with an optional margin. `preset_anchors` returns the four anchors a preset
stands for, so a tool that writes anchors itself reads the same table the control
does.

A control is never smaller than `combined_minimum_size`, which is the larger of
`custom_minimum_size` and what the control needs to show what it holds. When the
anchors ask for less, `GrowDirection` decides which edge moves. The minimum size
is cached and invalidated by `update_minimum_size`, which propagates to every
ancestor and marks the layout dirty; anything that changes a control's measured
size calls it.

Inside a container, anchors and offsets are ignored: the container assigns the
rectangle, and `SizeFlags` decides what the child does with it. `Fill` takes the
whole slot, `Expand` claims a share of the leftover space in proportion to
`stretch_ratio`, and `ShrinkCenter` and `ShrinkEnd` place a minimum-sized child
within the slot. A box container stacks its children along one axis, separated by
`separation`; a margin container insets them by its `margin_*` constants; a
centre container centres each at its minimum size; a panel container draws a
panel and insets by its margins; a grid container arranges them in rows of
`columns`; a scroll container shows a window onto one larger child and adds the
bars it needs; a tab container shows the child of the current tab under a bar of
titles. A popup is placed by its owner, at a position, above the rest of the tree.

## Properties

What a kind of control holds beyond layout is set and read by name, with the
keys a `.ui` document uses. `set`, `set_flag`, `number`, `flag` and `text` answer
`false`, zero or an empty string for a key the control does not have.

| Keys | Controls |
| --- | --- |
| `preset`, `anchor_left`, `anchor_top`, `anchor_right`, `anchor_bottom`, `offset_left`, `offset_top`, `offset_right`, `offset_bottom`, `min_width`, `min_height`, `h_size_flags`, `v_size_flags`, `stretch_ratio`, `visible`, `clip_contents`, `mouse_filter`, `focus_mode`, `modulate`, `opacity`, `theme_type` | every control |
| `text`, `align`, `valign`, `font_size`, `color` | `Label`; `text`, `align` and `font_size` on `Button`; `text` and `font_size` on `CheckBox` |
| `minimum`, `maximum`, `step`, `page`, `value`, `ratio` | `ProgressBar`, `Slider` |
| `fill_mode`, `show_percentage` | `ProgressBar` |
| `vertical` | `Slider`, `BoxContainer`, `ScrollContainer` |
| `disabled`, `toggle_mode`, `pressed` | `Button`, `CheckBox` |
| `text`, `placeholder`, `editable`, `secret`, `max_length`, `caret` | `LineEdit` |
| `separation` | box containers |
| `h_separation`, `v_separation` | `GridContainer` |
| `margin_left`, `margin_top`, `margin_right`, `margin_bottom` | `MarginContainer` |
| `columns` | `GridContainer` |
| `horizontal`, `vertical` | `ScrollContainer` |
| `current`, `tab_count` | `TabContainer` |
| `open`, `close_on_outside_click`, `item_count` | `Popup`, `PopupMenu` |

Layout, visibility and input are also typed: `set_anchor`, `set_offset`,
`set_position`, `set_size`, `set_visible`, `set_modulate`, `set_mouse_filter`,
`set_focus_mode` and their readers. `set_text`, `set_value`, `set_tab_title`,
`set_scroll`, `set_texture`, `set_icon`, `set_caret`, `select_all`, `deselect`,
`add_item`, `add_check_item`, `add_separator`, `clear_items`, `set_item_disabled`,
`set_item_checked`, `popup_at` and `close` cover the rest.

## Input

`mouse_filter` decides hit-testing: `Stop` consumes pointer events, `Pass` hands
them to the parent afterwards, and `Ignore` makes the control invisible to the
pointer. Decorative elements are `Ignore` so they do not eat clicks: `Label`,
`TextureRect` and `ProgressBar` already are. Each kind handles the events it
understands with `local` set, and what it does not handle bubbles to the parent
until a `Stop` filter or a handled result ends the walk.

`focus_mode` opts a control into keyboard focus. `grab_focus`, `release_focus`
and `has_focus` go through the owning `Ui`, and `set_focus_neighbor`,
`set_focus_next` and `set_focus_previous` override the default traversal.

## Theme lookup

`theme_stylebox`, `theme_color`, `theme_constant` and `theme_font_size` resolve a
named item in this order: the control's own overrides (`add_color_override` and
friends), each ancestor that carries a `Theme`, nearest first, then the `Ui`
fallback theme. At each theme the control's type chain is tried: the
`theme_type` variation first when set, then the class names of the control, each
following the theme's `set_type_base` chain. `Button` resolves as `Button`,
`BaseButton`, `Control`. `set_theme` keeps the theme alive for as long as the
control lives.

## Callbacks

`on_pressed`, `on_toggled`, `on_value_changed`, `on_text_changed`,
`on_text_submitted`, `on_tab_changed`, `on_closed`, `on_item_selected`,
`on_resized`, `on_focus_entered`, `on_focus_exited`, `on_mouse_entered` and
`on_mouse_exited` set what happens to a control. They are raised in the order the
events happened, once the call that caused them has returned, so a callback sees
the tree in its settled state and may call back into it. They are dropped with
the control.
