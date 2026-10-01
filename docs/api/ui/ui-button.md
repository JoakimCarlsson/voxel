# Buttons

```cpp
#include <voxel/ui_button.hpp>
```

`BaseButton` carries the behaviour and `Button` and `CheckBox` carry the
appearance.

## BaseButton

Press and release, keyboard activation with space and enter, an optional toggle
mode, and a disabled state. A press only fires when the release happens inside
the control, so dragging off a button cancels it; leaving the control or losing
focus clears the held state.

`state()` collapses all of that into `ButtonState::Normal`, `Hover`, `Pressed`
or `Disabled`, which is what a subclass uses to pick a stylebox.

```cpp
auto& quit = menu.add<voxel::ui::Button>("Quit");
quit.on_pressed = [this] { voxel::request_quit(); };

auto& invert = menu.add<voxel::ui::CheckBox>("Invert look");
invert.set_pressed(settings.invert_look);
invert.on_toggled = [this](bool on) { settings.invert_look = on; };
```

`on_pressed` fires on activation; `on_toggled` fires with the new value
whenever a toggle button changes, including from `set_pressed`. `BaseButton`
also has `set_disabled`, `set_toggle_mode`, `held()` and `state()`, a
`ButtonState` of `Normal`, `Hover`, `Pressed` or `Disabled`; `Button` and
`CheckBox` add `set_text`, and `Button` adds `set_icon` and
`set_horizontal_alignment`.

## Button

Draws the stylebox for the current state, the `focus` stylebox over it while
focused, and then the text and optional icon inside the stylebox's content
margins. `set_horizontal_alignment` places that content; the icon sits before
the text with `h_separation` between them. `set_icon` takes a `TextureId` and
its size.

The minimum size is the measured text plus the icon plus the separation plus
the stylebox margins, so a button in a container is never clipped.

## CheckBox

A toggle button drawn as a box and a label. The box uses the `box_color`,
`box_border_color` and `check_color` theme colours at `box_size`, and the label
follows after `h_separation`. It sets `toggle_mode` in its constructor, so
`pressed()` is the checked state.
