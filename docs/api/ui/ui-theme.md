# Theme

```rust
use voxel_ui::{Color, StyleBox, Theme, default_theme, flat_style};
```

A `Theme` maps a control type and an item name to a value. Four item kinds
exist: styleboxes, colours, constants and font sizes. Widgets never hardcode an
appearance; they ask for a named item and the lookup chain in
[Node](ui-node.md) answers it. `Theme` stores each kind with
`set_stylebox`, `set_color`, `set_constant` and `set_font_size`, each taking the
type name, the item name and the value, reads them back as `Option` values that
are `None` when absent (`stylebox`, `color`, `constant`, `font_size`), and
`has_type` and `clear` inspect and empty it. Lookups answer by value and
`type_base` returns a `&str`. Themes are stored in the control world, and a
control that was given one keeps it for as long as the world lives.

```rust
let mut theme = Theme::default();
theme.set_type_base("DangerButton", "Button");
theme.set_color("DangerButton", "font_color", Color::new(0.9, 0.2, 0.2, 1.0));

let handle = world.themes_mut().insert(theme);
if let Some(control) = world.control_mut(button) {
    control.theme = Some(handle);
    control.variation = "DangerButton".to_owned();
}
world.propagate_theme_changed(button);
```

`set_type_base` makes one type inherit another, which is how a variation picks
up everything it does not restate. `default_theme()` builds the dark theme the
engine falls back to, with entries for every built-in widget.

## StyleBox

A `StyleBox` is the background behind a widget state; the control tree draws it.
`StyleKind` selects the form:

| Kind | Draws |
| --- | --- |
| `Empty` | nothing, but still contributes `content_margins` |
| `Flat` | a filled, optionally rounded rectangle with an optional border |
| `Texture` | a nine-patch from `texture`, sliced by `texture_margins` |
| `Line` | a horizontal or vertical rule, used for separators |

`content_margins` is the padding a widget lays its content out inside;
`content_rect` applies it and `minimum_size` reports what it costs. A widget
that draws a stylebox adds that minimum to its own measured size, which is why
a button's padding shows up in its minimum size without the button knowing the
numbers.

`expand_margins` grows the drawn rectangle outside the widget without affecting
layout, which suits a focus ring or a glow. `Margins` holds the four sides and
`size()` returns their totals.

`flat_style(color, corner_radius, margins)` and `empty_style(margins)` build the
two common cases in one call.

## Item names

The built-in widgets look up these names. A custom theme only has to override
what it wants to change.

| Type | Items |
| --- | --- |
| `Panel`, `PanelContainer`, `Popup` | `panel` |
| `Label` | `font_color`, `font_shadow_color`, `font_size`, `line_spacing` |
| `BoxContainer` | `separation` |
| `MarginContainer` | `margin_left`, `margin_top`, `margin_right`, `margin_bottom` |
| `GridContainer` | `h_separation`, `v_separation` |
| `Button` | `normal`, `hover`, `pressed`, `disabled`, `focus`, `font_color`, `font_hover_color`, `font_pressed_color`, `font_disabled_color`, `font_size`, `h_separation` |
| `CheckBox` | `normal`, `focus`, `box_color`, `box_border_color`, `check_color`, `box_size`, `h_separation`, `font_color`, `font_disabled_color`, `font_size` |
| `ProgressBar` | `background`, `fill`, `font_color`, `font_size`, `minimum_height` |
| `Slider` | `slider`, `grabber_area`, `grabber_color`, `grabber_hover_color`, `grabber_size`, `thickness` |
| `ScrollBar` | `scroll`, `grabber`, `grabber_hover`, `thickness`, `minimum_grabber` |
| `ScrollContainer` | `wheel_step` |
| `LineEdit` | `normal`, `focus`, `read_only`, `font_color`, `placeholder_color`, `selection_color`, `caret_color`, `font_size`, `minimum_width`, `caret_width` |
| `TabContainer` | `panel`, `tab_selected`, `tab_unselected`, `tab_hovered`, `font_selected_color`, `font_unselected_color`, `font_size`, `h_separation` |
| `PopupMenu` | `panel`, `hover`, `font_color`, `font_disabled_color`, `font_shortcut_color`, `separator_color`, `check_color`, `font_size`, `h_separation`, `v_separation`, `item_padding` |
