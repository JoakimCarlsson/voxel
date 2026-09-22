# Panel, Label and TextureRect

```cpp
#include <voxel/ui_widgets.hpp>
```

The three passive widgets. All are `MouseFilter::Ignore` by default so they
never swallow a click meant for the world behind them.

## Panel

Draws the `panel` stylebox over its whole rectangle. It is the background for a
heads-up display group or a dialog. Unlike `PanelContainer` it does not lay its
children out; use it when the children position themselves with anchors.

## Label

Draws `text` with the `font_color`, `font_size` and `line_spacing` theme items.
Newlines split the text into lines; there is no automatic wrapping.
`HorizontalAlignment` and `VerticalAlignment` place the block inside the
control, which is what centres a message without measuring it by hand.

`get_minimum_size` measures every line through the canvas, so a label in a
container sizes that container correctly before anything is drawn. Changing the
text calls `update_minimum_size` and re-lays out the tree.

```cpp
auto& ammo = hud.add<voxel::ui::Label>();
ammo.set_horizontal_alignment(voxel::ui::HorizontalAlignment::Right);
ammo.set_text(std::to_string(magazine) + " / " + std::to_string(reserve));
```

## TextureRect

Draws a `TextureId` obtained from `Canvas::create_texture`. `set_texture` takes
the handle and the texture's pixel size, which `StretchMode` needs:

| Mode | Result |
| --- | --- |
| `Scale` | fills the control, ignoring aspect |
| `Keep` | native size at the top left |
| `KeepCentered` | native size, centred |
| `KeepAspect` | largest fit that preserves aspect, at the top left |
| `KeepAspectCentered` | the same, centred |
| `Tile` | repeats across the control |

`Keep` and `KeepCentered` report the texture size as the minimum size; the
others report nothing, so a container is free to size them. `set_flip_h` and
`set_flip_v` mirror the texture coordinates.
