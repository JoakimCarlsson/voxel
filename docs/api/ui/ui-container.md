# Containers

```cpp
#include <voxel/ui_container.hpp>
```

A `Container` owns the rectangles of its children. It overrides
`layout_children` to call `sort_children`, and each subclass implements that by
calling `fit_child_in_rect` once per child. Anchors and offsets are ignored
inside a container: the slot comes from the container and `SizeFlags` decides
what the child does with it.

`sortable_children` is the list a container works on — visible children that are
not `top_level`. A hidden child costs nothing and a [popup](ui-popup.md) is not
laid out by its parent.

`fit_child_in_rect` applies the flags. With `Fill` the child takes the whole
slot; without it the child is its minimum size, placed at the start,
the centre or the end according to `ShrinkCenter` and `ShrinkEnd`.

## BoxContainer

`VBoxContainer` and `HBoxContainer` stack children along one axis, separated by
the `separation` constant. Every child gets its minimum size first; whatever is
left is shared between the children flagged `Expand`, in proportion to
`stretch_ratio`. `BoxContainer::set_vertical` flips the axis at runtime.

```cpp
auto& column = root.add<voxel::ui::VBoxContainer>();
column.set_anchors_and_offsets_preset(voxel::ui::LayoutPreset::FullRect);
auto& header = column.add<voxel::ui::Label>("Inventory");
auto& list = column.add<voxel::ui::ScrollContainer>();
list.set_v_size_flags(voxel::ui::SizeFlags::ExpandFill);
```

## MarginContainer

Insets its children by the `margin_left`, `margin_top`, `margin_right` and
`margin_bottom` constants. Override them per instance with
`add_constant_override` — this is the usual way to hold a heads-up display off
the screen edges.

## CenterContainer

Places each child at its minimum size in the centre, ignoring size flags.

## PanelContainer

Draws the `panel` stylebox behind its children and lays them out inside that
stylebox's content margins, so the padding comes from the theme rather than
from the layout code.

## GridContainer

Fills left to right, wrapping every `columns` children, which `set_columns` sets. Column widths and row
heights are the maxima of the cells in them, separated by `h_separation` and
`v_separation`; leftover space is shared evenly.
