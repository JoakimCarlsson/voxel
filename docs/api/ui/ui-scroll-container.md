# ScrollContainer

```cpp
#include <voxel/ui_scroll_container.hpp>
```

Shows one child through a smaller window, with scrollbars that appear only when
the child does not fit.

```cpp
auto& log = panel.add<voxel::ui::ScrollContainer>();
log.set_anchors_and_offsets_preset(voxel::ui::LayoutPreset::FullRect);
log.set_horizontal_scroll_enabled(false);
auto& lines = log.add<voxel::ui::VBoxContainer>();
```

The container creates its two `ScrollBar` children in its constructor; the
first other child is the content. Each layout pass measures that child, decides
whether each bar is needed — a vertical bar narrows the viewport, which can in
turn force a horizontal one — sizes the bars' `page` and `maximum` to the
viewport and the content, and places the content at the negated scroll offset.

The content keeps its full minimum size along any axis that can scroll and is
stretched to the viewport along any axis that cannot. `set_horizontal_scroll_enabled`
and `set_vertical_scroll_enabled` are what a vertical-only list turns off.

`clip_contents` is set, so anything outside the viewport is neither drawn nor
hit-tested.

The wheel scrolls by the `wheel_step` constant on whichever axis has a visible
bar. `set_scroll` and `scroll` read and write the offset directly, and
`horizontal_bar` and `vertical_bar` expose the ranges for anything else.
