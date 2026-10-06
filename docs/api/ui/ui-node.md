# Node

```rust
use voxel_ui::{Control, Handle as Node, Kind, World};
```

A control of an interface is a `Control` stored in the `World` arena and named
by a `Node` handle. A handle to a control that was removed answers `None` from
`world.control(node)` and every `World` method taken with it does nothing, so a
game can keep one without it dangling. See [Ui](ui.md) for how a game reaches
the `World`.

```rust
let world = context.scene.ui_mut().world_mut();
let panel = world.create_control_of(Kind::PanelContainer);
world.add_child(root, panel);
world.set_anchors_preset(panel, 12, false);
world.set_offsets_preset(panel, 12, 0.0);
world.set_custom_minimum(panel, Vec2::new(0.0, 96.0));

let quit = world.create_control_of(new_kind(4, false));
world.add_child(panel, quit);
world.set_text(quit, b"Quit");
```

A control is removed with `destroy_tree(node)`, with everything under it;
`destroy_control` removes one and leaves its children without a parent.
`reparent` moves a control with its subtree, `add_child` and `take_child` attach
and detach one, and `control(node).parent` and `.children` and `find(node, name)`
walk the tree. Names are bytes, set with `control_mut(node).name`.

## Kinds

`Kind` names the controls the engine provides: `Control`, `Panel`, `Label`,
`TextureRect`, `Button`, `CheckBox`, `ProgressBar`, `Slider`, `ScrollBar`,
`LineEdit`, `Box` (plain, column or row), `Margin`, `Center`, `PanelContainer`,
`Grid`, `Scroll`, `Tabs`, `Popup` and `PopupMenu`. Variants that hold state carry
a data struct (`ButtonData`, `RangeData` and so on) from `voxel_ui::kind`.
`new_kind(code, vertical)` builds a kind from its numeric code: 1 `Panel`, 2
`Label`, 3 `TextureRect`, 4 `Button`, 5 `CheckBox`, 6 `ProgressBar`, 7
`Slider`, 8 `ScrollBar`, 9 `LineEdit`, 10 to 12 plain, column and row boxes, 13
`Margin`, 14 `Center`, 15 `PanelContainer`, 16 `Grid`, 17 `Scroll`, 18 `Tabs`, 19
`Popup`, 20 `PopupMenu`; anything else is `Control`.

They are not extended by subclassing; a game customises one with properties,
themes, overrides and reading notes. `World::create_control(code, vertical)` also
adds the two scroll bars of a scroll container, named `horizontal_scroll` and
`vertical_scroll`.

## Position and size

Each side carries an anchor and an offset. The anchor is a fraction of the parent
rectangle; the offset is pixels added to it:

```
edge = offset[side] + anchor[side] * parent_size[axis]
```

That single expression is the whole solver. `Control::anchor` and `offset` are
arrays in left, top, right, bottom order. `set_anchors_preset(node, preset,
keep_offsets)` and `set_offsets_preset(node, preset, margin)` write the sets for
the common presets, numbered 0 to 15 in this order: top left, top right, bottom
left, bottom right, centre left, centre top, centre right, centre bottom,
centre, left wide, top wide, right wide, bottom wide, vertical centre wide,
horizontal centre wide, full rect. `preset_anchors(preset)` returns the four
anchors a preset stands for, so a tool that writes anchors itself reads the same
table the control does. `set_anchor`, `set_offset`, `set_position`, `set_size`
and `set_rect` change one part and queue a layout.

A control is never smaller than `combined_minimum`, which is the larger of
`custom_minimum` (set with `set_custom_minimum`) and what the control needs to
show what it holds. When the anchors ask for less, `GrowDirection` (`Begin`,
`End`, `Both`; `set_grow`) decides which edge moves. The minimum size is cached
and invalidated by `update_minimum_size`, which propagates to every ancestor and
marks the layout dirty; anything that changes a control's measured size calls it.

Inside a container, anchors and offsets are ignored: the container assigns the
rectangle, and `SizeFlags` (`h_flags`, `v_flags`) decides what the child does
with it. `FILL` takes the whole slot, `EXPAND` claims a share of the leftover
space in proportion to `stretch_ratio`, and `SHRINK_CENTER` and `SHRINK_END`
place a minimum-sized child within the slot. A box container stacks its children
along one axis, separated by `separation`; a margin container insets them by its
`margin_*` constants; a centre container centres each at its minimum size; a
panel container draws a panel and insets by its margins; a grid container
arranges them in rows of `columns`; a scroll container shows a window onto one
larger child and adds the bars it needs; a tab container shows the child of the
current tab under a bar of titles. A popup is placed by its owner, at a
position, above the rest of the tree.

## Properties

What a kind of control holds beyond layout is set and read by name, with the
keys a `.ui` document uses: `set_property(node, key, &Value) -> bool` and
`get_property(node, key) -> Option<Value>`. `Value` is `Number(f64)` (booleans
are 0 and 1), `Text(Vec<u8>)`, `Color` or `List`. `set_property` returns `false`
for a key the control does not have, and `get_property` returns `None`.
`apply_record` applies a whole authored component record.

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

Layout, visibility and input are also typed: `set_visible`, `set_alignment`,
`set_vertical`, `set_columns`, and the `mouse_filter`, `focus_mode`, `modulate`,
`stretch_ratio` and `clip_contents` fields of `Control`. Widgets have their own
setters: `set_text`, `range_set_value`, `range_set_minimum`, `range_set_maximum`,
`range_set_step`, `range_set_page`, `range_set_ratio`, `button_set_disabled`,
`button_set_toggle`, `button_set_pressed`, `set_tab_title`, `set_current_tab`,
`menu_add_item`, `menu_clear`, `menu_set_disabled` and `menu_set_checked`. A
line edit's selection is on `LineEditData` (`select_all`, `deselect`,
`has_selection`).

## Input

`mouse_filter` (`MouseFilter`) decides hit-testing: `Stop` consumes pointer
events, `Pass` hands them to the parent afterwards, and `Ignore` makes the
control invisible to the pointer. Decorative elements are `Ignore` so they do
not eat clicks: `Label`, `TextureRect` and `ProgressBar` already are. Each kind
handles the events it understands with `local` set, and what it does not handle
bubbles to the parent until a `Stop` filter or a handled result ends the walk.

`focus_mode` (`FocusMode`: `None`, `Click`, `All`) opts a control into keyboard
focus. `grab_focus`, `release_focus` and `has_focus` go through the owning
interface, and the `focus_neighbor`, `focus_next` and `focus_previous` fields
override the default traversal.

## Theme lookup

`theme_stylebox`, `theme_color`, `theme_constant` and `theme_font_size` resolve a
named item in this order: the control's own `overrides` (maps by item name), each
ancestor that carries a `Theme` through its `theme` field, nearest first, then the
interface fallback theme. At each theme the control's type chain is tried: the
`variation` type first when set, then the class names of the control
(`Kind::theme_types`), each following the theme's `set_type_base` chain. `Button`
resolves as `Button`, `BaseButton`, `Control`. A missing stylebox is empty, a
missing colour is white, a missing constant is 0 and a missing font size is 16.
Themes live in the world (`world.themes_mut().insert(theme)` returns the handle
a control's `theme` field takes), so a control keeps its theme alive for as long
as the world does; call `propagate_theme_changed(node)` after changing one.

## Notes

What happens to a control is recorded as a `Note` rather than raised as a
callback; see [Ui](ui.md#notes). `NoteKind::Pressed`, `Toggled`, `ValueChanged`,
`TextChanged`, `TextSubmitted`, `TabChanged`, `PopupClosed`, `ItemSelected`,
`Resized`, `FocusEntered`, `FocusExited`, `MouseEntered` and `MouseExited` name
what happened, in the order the events happened.
