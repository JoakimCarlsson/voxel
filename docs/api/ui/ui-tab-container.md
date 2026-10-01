# TabContainer

```cpp
#include <voxel/ui_tab_container.hpp>
```

Shows one child at a time with a tab strip above it. Every non-top-level child
is a page, in order; `set_tab_title` names the tab at an index and
`tab_count` reports how many pages there are.

```cpp
auto& tabs = window.add<voxel::ui::TabContainer>();
tabs.set_anchors_and_offsets_preset(voxel::ui::LayoutPreset::FullRect);
tabs.add<voxel::ui::VBoxContainer>();
tabs.add<voxel::ui::VBoxContainer>();
tabs.set_tab_title(0, "Graphics");
tabs.set_tab_title(1, "Audio");
tabs.on_tab_changed = [this](std::size_t index) { remember(index); };
```

The strip is drawn by the container rather than by child controls: tab widths
come from measuring the titles inside the `tab_selected` stylebox's content
margins, and a click in the strip selects the tab under it. Below the strip the
`panel` stylebox is drawn and the current page is laid out inside its content
margins.

Sorting sets each page's visibility, so only the current page is laid out,
drawn and hit-tested. `set_current_tab` clamps to the page count and fires
`on_tab_changed` only on a real change.
