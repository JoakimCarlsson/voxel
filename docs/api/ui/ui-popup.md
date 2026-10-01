# Popup and PopupMenu

```cpp
#include <voxel/ui_popup.hpp>
```

A `Popup` is a container that escapes its parent. `top_level` is true, so its
parent neither positions it nor draws it; the owning [`Ui`](ui.md) keeps a
stack of open popups, lays them out at their own minimum size, and draws and
hit-tests them above the rest of the tree, newest last.

`popup_at` opens one at a viewport position and `close` closes it, firing
`on_closed`. `set_close_on_outside_click(false)` keeps a popup open when the
click lands elsewhere; otherwise the `Ui` closes it before delivering that
click. Escape closes the newest one.

A popup stays a child of some control in the tree — that is what keeps its
theme lookup and its lifetime tied to its owner — it simply lays out and draws
independently.

## PopupMenu

A list of items rather than a container of controls, because a menu row is not
worth a control each.

```cpp
auto& menu = viewport.add<voxel::ui::PopupMenu>();
menu.add_item("Duplicate", "Ctrl+D");
menu.add_check_item("Snap to grid", true);
menu.add_separator();
menu.add_item("Delete", "Del");
menu.on_item_selected = [this](std::size_t index) { run(index); };

menu.popup_at(input.mouse_position());
```

`PopupItem` carries the label, an optional shortcut hint drawn right-aligned, a
disabled flag, and the checkable and checked flags. `add_separator` inserts a
rule that is never hovered or selected. `clear_items`, `set_item_disabled`,
`set_item_checked`, `item_checked` and `item_count` edit and read the list.

The minimum size is the widest item plus the panel margins, so the menu sizes
itself to its content when it opens. Selecting an item toggles it when
checkable, fires `on_item_selected` with its index, and closes the menu.
Disabled items are drawn in `font_disabled_color` and swallow the click.
