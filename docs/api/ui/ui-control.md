# Control

```cpp
#include <voxel/ui_control.hpp>
```

`Control` is the base of every interface element: a rectangle with a layout
rule, a theme lookup, a draw hook and an input hook. Controls own their
children through `std::unique_ptr`, so a tree is destroyed by destroying its
root.

```cpp
auto& panel = parent.add<voxel::ui::Panel>();
panel.set_anchors_and_offsets_preset(voxel::ui::LayoutPreset::BottomWide);
panel.set_custom_minimum_size({0.0F, 96.0F});
```

## Position and size

Each side carries an anchor and an offset. The anchor is a fraction of the
parent rectangle; the offset is pixels added to it:

```
edge = offset[side] + anchor[side] * parent_size[axis]
```

That single expression is the whole solver. `LayoutPreset` writes anchor and
offset sets for the common cases — a corner, a centred box, a wide strip, the
full rectangle. `set_anchors_and_offsets_preset` applies both and takes an
optional margin.

`preset_anchors` returns the four anchors a `LayoutPreset` stands for as a
`PresetAnchors`, so a tool that writes anchors itself — the editor's canvas
does — reads the same table the control does instead of keeping its own.

A control is never smaller than `combined_minimum_size`, which is the larger of
`custom_minimum_size` and the virtual `get_minimum_size`. When the anchors ask
for less, `GrowDirection` decides which edge moves to make room.

The minimum size is cached and invalidated by `update_minimum_size`, which
propagates to every ancestor and marks the layout dirty. Anything that changes
a control's measured size — a label's text, a theme constant, a new child —
calls it.

| Type | Values |
| --- | --- |
| `Side` | `Left`, `Top`, `Right`, `Bottom` |
| `LayoutPreset` | `TopLeft`, `TopRight`, `BottomLeft`, `BottomRight`, `CenterLeft`, `CenterTop`, `CenterRight`, `CenterBottom`, `Center`, `LeftWide`, `TopWide`, `RightWide`, `BottomWide`, `VCenterWide`, `HCenterWide`, `FullRect` |
| `GrowDirection` | `Begin`, `End`, `Both` |
| `SizeFlags` | `None`, `Fill`, `Expand`, `ShrinkCenter`, `ShrinkEnd`, `ExpandFill`; combine with `|` and test with `has_flag` |
| `MouseFilter` | `Stop`, `Pass`, `Ignore` |
| `FocusMode` | `None`, `Click`, `All` |
| `EventKind` | `MouseMotion`, `MouseButton`, `MouseWheel`, `Key`, `Text` |

`anchor_begin` and `anchor_end` are the constants 0 and 1. `set_anchor(side,
value, keep_offset)` and `set_offset(side, value)` write one side, and
`set_anchors_preset`, `set_offsets_preset` and `set_anchors_and_offsets_preset`
write all four. `set_position`, `set_size` and `set_rect` write the rectangle
through the anchors, and `global_position` and `global_rect` read it in
interface space. `Event` carries `kind`, the viewport-space `position`, the
`local` position, `relative` motion, `wheel`, `button`, `key`, `pressed`,
`repeat`, the `shift`, `control` and `alt` modifiers and, for `Text`, `text`.

## Containers take over

Inside a [container](ui-container.md), anchors and offsets are ignored: the
container assigns the rectangle, and `SizeFlags` decides what the child does
with it. `Fill` takes the whole slot, `Expand` claims a share of the leftover
space in proportion to `stretch_ratio`, and `ShrinkCenter` and `ShrinkEnd`
place a minimum-sized child within the slot.

## Theme lookup

`theme_stylebox`, `theme_color`, `theme_constant` and `theme_font_size` resolve
a named item in this order:

1. this control's own overrides (`add_color_override` and friends),
2. each ancestor that carries a `Theme`, nearest first,
3. the `Ui` fallback theme.

At each theme the control's type chain is tried in turn: the
`theme_type_variation` first when set, then the class names collected by
`collect_theme_types`, each following the theme's `set_type_base` chain. A
class contributes its own name and then calls its base, so `Button` resolves as
`Button`, `BaseButton`, `Control`.

## Input

`mouse_filter` decides hit-testing: `Stop` consumes pointer events, `Pass`
hands them to the parent afterwards, and `Ignore` makes the control invisible
to the pointer. Decorative elements should be `Ignore` so they do not eat
clicks — `Label`, `TextureRect` and `ProgressBar` already are.

`gui_input` receives the event with `local` set and returns whether it handled
it. Unhandled events bubble to the parent until a `Stop` filter or a handled
result ends the walk.

`is_ancestor_of` answers whether a control is this one or sits below it, which
is what the `Ui` uses to drop hover and focus pointers into a subtree it is
about to lose.

`focus_mode` opts a control into keyboard focus. `grab_focus`, `release_focus`
and `has_focus` go through the owning `Ui`, and `set_focus_neighbor`,
`set_focus_next` and `set_focus_previous` override the default traversal.

## Virtual hooks

| Hook | Purpose |
| --- | --- |
| `get_minimum_size` | measured size before custom minimum and flags |
| `has_point` | hit-test in local coordinates |
| `top_level` | draw and hit-test outside the parent, as `Popup` does |
| `draw` | emit draw calls in local coordinates |
| `gui_input` | handle a routed event |
| `layout_children` | assign child rectangles; containers override it |
| `collect_theme_types` | contribute this class to the theme type chain |
| `theme_changed`, `resized`, `focus_entered`, `focus_exited`, `mouse_entered`, `mouse_exited` | notifications |

The matching `on_resized`, `on_focus_entered`, `on_focus_exited`,
`on_mouse_entered` and `on_mouse_exited` callbacks let a game react without
subclassing.
