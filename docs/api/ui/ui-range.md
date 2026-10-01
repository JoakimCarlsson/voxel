# Range, ProgressBar, Slider and ScrollBar

```cpp
#include <voxel/ui_range.hpp>
```

`Range` is the shared numeric model: a value clamped to `[minimum, maximum -
page]` and snapped to `step`. `ratio` maps it to `[0, 1]` and `set_ratio` maps
back, which is what every subclass draws and drags with. `page` is the visible
portion of the span and stays zero for anything that is not a scrollbar.

Setting the value fires the virtual `value_changed` and the `on_value_changed`
callback, and only when the clamped value actually moves.

## ProgressBar

A read-only bar: the `background` stylebox with the `fill` stylebox drawn over
`ratio` of it. `set_fill_mode` and `FillMode` pick the direction — `BeginToEnd`, `EndToBegin`,
`TopToBottom` or `BottomToTop`. `set_show_percentage` draws the rounded
percentage centred in the bar.

```cpp
auto& health = hud.add<voxel::ui::ProgressBar>();
health.set_maximum(max_health);
health.set_show_percentage(false);
health.add_stylebox_override("fill", voxel::ui::flat_style({0.8F, 0.2F, 0.2F}, 4.0F));
```

## Slider

An editable range. Dragging the grabber, clicking the track, the mouse wheel
and the arrow keys all move the value by `step`. `set_vertical` runs it bottom
to top instead of left to right. It takes focus, so keyboard and gamepad
navigation reach it.

## ScrollBar

A range whose grabber length is proportional to `page / (maximum - minimum)`,
floored at the `minimum_grabber` constant. Dragging the grabber keeps the grab
point under the pointer; clicking the track jumps the grabber to the click.
[`ScrollContainer`](ui-scroll-container.md) owns two of them and a game rarely
constructs one directly.
