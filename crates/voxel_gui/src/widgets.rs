//! The basic widgets that prove the core: buttons, icon buttons and checkboxes.
//!
//! Each is a thin element over [`Div`]: it builds its container from the theme
//! the first time it is measured and delegates layout and painting to it. More
//! widgets are written the same way.

use std::rc::Rc;

use crate::behavior::{Behavior, Interactive};
use crate::color::Rgba;
use crate::div::{Div, h_flex};
use crate::draw::RectStyle;
use crate::element::{Element, LayoutContext, PaintContext};
use crate::geometry::{Point, Rect, Size};
use crate::input::{CursorShape, FocusId};
use crate::label::{Tone, icon, text};
use crate::style::{Style, Styled};
use crate::theme::Theme;

/// How a button looks.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum Appearance {
    /// A framed button.
    #[default]
    Normal,
    /// A framed button in the accent colour.
    Primary,
    /// No frame until the pointer is over it.
    Flat,
}

/// A button with a label, an icon or both.
pub struct Button<M> {
    /// The words.
    label: Option<String>,
    /// The icon glyph.
    glyph: Option<char>,
    /// The look.
    appearance: Appearance,
    /// Whether the button refuses input and is drawn dim.
    disabled: bool,
    /// How the button is sized in its parent.
    style: Style,
    /// What the button does with input.
    behavior: Behavior<M>,
    /// The container, built on first use.
    div: Option<Div<M>>,
}

/// A button with a label.
pub fn button<M>(label: impl Into<String>) -> Button<M> {
    Button {
        label: Some(label.into()),
        glyph: None,
        appearance: Appearance::Normal,
        disabled: false,
        style: Style::default(),
        behavior: Behavior::default(),
        div: None,
    }
}

/// A flat square button with an icon.
pub fn icon_button<M>(glyph: char) -> Button<M> {
    Button {
        label: None,
        glyph: Some(glyph),
        appearance: Appearance::Flat,
        disabled: false,
        style: Style::default(),
        behavior: Behavior::default(),
        div: None,
    }
}

impl<M> Button<M> {
    /// Puts an icon before the label.
    pub fn icon(mut self, glyph: char) -> Self {
        self.glyph = Some(glyph);
        self
    }

    /// Draws the button in the accent colour.
    pub fn primary(mut self) -> Self {
        self.appearance = Appearance::Primary;
        self
    }

    /// Draws no frame until the pointer is over the button.
    pub fn flat(mut self) -> Self {
        self.appearance = Appearance::Flat;
        self
    }

    /// Refuses input and draws the button dim.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Builds the container for a theme.
    fn build(&mut self, theme: &Theme) {
        if self.div.is_some() {
            return;
        }
        let palette = theme.palette;
        let tone = if self.disabled {
            Tone::Disabled
        } else {
            Tone::Primary
        };
        let square = self.label.is_none();
        let pad = theme.metrics.frame_padding;
        let mut div = h_flex::<M>();
        *div.style_mut() = Style {
            axis: crate::geometry::Axis::Horizontal,
            align: crate::style::Align::Center,
            justify: crate::style::Justify::Center,
            gap: 4.0,
            padding: if square {
                crate::geometry::Edges::all(3.0)
            } else {
                pad
            },
            radii: crate::geometry::Corners::all(theme.metrics.radius),
            width: self.style.width,
            height: self.style.height,
            flex_grow: self.style.flex_grow,
            align_self: self.style.align_self,
            min_width: self.style.min_width,
            max_width: self.style.max_width,
            ..Style::default()
        };
        let style = div.style_mut();
        if !self.disabled {
            let (rest, hover, active): (Rgba, Rgba, Rgba) = match self.appearance {
                Appearance::Normal => (
                    palette.input_field,
                    palette.input_hovered,
                    palette.input_active,
                ),
                Appearance::Primary => (
                    theme.accent.alpha(0.35),
                    theme.accent.alpha(0.5),
                    theme.accent.alpha(0.65),
                ),
                Appearance::Flat => (
                    Rgba::TRANSPARENT,
                    palette.input_hovered,
                    palette.input_active,
                ),
            };
            style.background = rest.into();
            style.hover_background = Some(hover.into());
            style.active_background = Some(active.into());
            style.focus_border_color = Some(theme.accent);
        } else if self.appearance != Appearance::Flat {
            style.background = palette.input_field.alpha(0.5).into();
        }
        if self.appearance != Appearance::Flat {
            style.border_width = theme.metrics.border;
            style.border_color = if self.appearance == Appearance::Primary && !self.disabled {
                theme.accent
            } else {
                palette.border
            };
        } else {
            style.border_width = theme.metrics.border;
            style.border_color = Rgba::TRANSPARENT;
        }
        if let Some(glyph) = self.glyph {
            div = div.child(icon(glyph).tone(tone));
        }
        if let Some(label) = self.label.take() {
            div = div.child(text(label).tone(tone));
        }
        if self.disabled {
            self.behavior.click = None;
        }
        *div.behavior_mut() = std::mem::take(&mut self.behavior);
        self.div = Some(div);
    }
}

impl<M> Styled for Button<M> {
    /// How the button is sized in its parent.
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl<M> Interactive<M> for Button<M> {
    /// What the button does with input.
    fn behavior_mut(&mut self) -> &mut Behavior<M> {
        &mut self.behavior
    }
}

impl<M> Element<M> for Button<M> {
    /// The button's own style.
    fn layout_style(&self) -> Style {
        self.style
    }

    /// The container's size.
    fn measure(&mut self, available: Size, cx: &mut LayoutContext<'_>) -> Size {
        self.build(cx.theme);
        match &mut self.div {
            Some(div) => div.measure(available, cx),
            None => Size::ZERO,
        }
    }

    /// Paints the container.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        self.build(cx.theme);
        if let Some(div) = &mut self.div {
            div.paint(bounds, cx);
        }
    }
}

/// The box of a checkbox, painted checked or not.
struct CheckBox {
    /// Whether the box is checked.
    checked: bool,
    /// Whether the box is dim.
    disabled: bool,
}

impl<M> Element<M> for CheckBox {
    /// A square of the theme's checkbox size.
    fn measure(&mut self, _available: Size, cx: &mut LayoutContext<'_>) -> Size {
        let side = cx.theme.metrics.checkbox;
        Size::new(side, side)
    }

    /// Paints the frame and, when checked, the accent fill and the tick.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        let palette = cx.theme.palette;
        let radius = cx.theme.metrics.radius;
        let dim = if self.disabled { 0.5 } else { 1.0 };
        if self.checked {
            cx.rect(
                bounds,
                &RectStyle::filled(cx.theme.accent.alpha(dim)).rounded(radius),
            );
            let inset = bounds.width() * 0.22;
            let tick = [
                Point::new(bounds.left() + inset, bounds.top() + bounds.height() * 0.52),
                Point::new(
                    bounds.left() + bounds.width() * 0.43,
                    bounds.bottom() - inset * 1.25,
                ),
                Point::new(bounds.right() - inset, bounds.top() + inset * 1.2),
            ];
            cx.list
                .polyline(&tick, palette.window_background, 1.6, false);
        } else {
            cx.rect(
                bounds,
                &RectStyle::filled(palette.input_field.alpha(dim))
                    .rounded(radius)
                    .bordered(cx.theme.metrics.border, palette.border),
            );
        }
    }
}

/// A box with a label that is checked or not.
pub struct Checkbox<M> {
    /// The words beside the box.
    label: Option<String>,
    /// Whether the box is checked.
    checked: bool,
    /// Whether the checkbox refuses input.
    disabled: bool,
    /// What a click sends, given the new value.
    on_toggle: Option<Rc<dyn Fn(bool) -> M>>,
    /// The focus name, if the checkbox takes the keyboard.
    focus: Option<FocusId>,
    /// How the checkbox is sized in its parent.
    style: Style,
    /// The container, built on first use.
    div: Option<Div<M>>,
}

/// A checkbox with a label, checked or not.
pub fn checkbox<M>(label: impl Into<String>, checked: bool) -> Checkbox<M> {
    Checkbox {
        label: Some(label.into()),
        checked,
        disabled: false,
        on_toggle: None,
        focus: None,
        style: Style::default(),
        div: None,
    }
}

impl<M: 'static> Checkbox<M> {
    /// Sends what `build` makes of the new value when the checkbox is clicked.
    pub fn on_toggle(mut self, build: impl Fn(bool) -> M + 'static) -> Self {
        self.on_toggle = Some(Rc::new(build));
        self
    }

    /// Refuses input and draws the checkbox dim.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Makes the checkbox take the keyboard, toggling on Enter and Space.
    pub fn focusable(mut self, id: FocusId) -> Self {
        self.focus = Some(id);
        self
    }

    /// Builds the container for a theme.
    fn build(&mut self, theme: &Theme) {
        if self.div.is_some() {
            return;
        }
        let mut div = h_flex::<M>()
            .items_center()
            .gap(6.0)
            .padding(crate::geometry::Edges::symmetric(0.0, 2.0));
        let tone = if self.disabled {
            Tone::Disabled
        } else {
            Tone::Primary
        };
        div = div.child(CheckBox {
            checked: self.checked,
            disabled: self.disabled,
        });
        if let Some(label) = self.label.take() {
            div = div.child(text(label).tone(tone));
        }
        let toggle = self.on_toggle.clone();
        let next = !self.checked;
        if let (Some(build), false) = (toggle, self.disabled) {
            div = div.on_click_with(move |_| build(next));
            div.behavior_mut().cursor = Some(CursorShape::Arrow);
        }
        if let (Some(id), false) = (self.focus, self.disabled) {
            div = div
                .focusable(id)
                .focus_border(theme.accent)
                .border(theme.metrics.border, Rgba::TRANSPARENT);
        }
        let own = self.style;
        let style = div.style_mut();
        style.width = own.width;
        style.height = own.height;
        style.flex_grow = own.flex_grow;
        style.align_self = own.align_self;
        self.div = Some(div);
    }
}

impl<M> Styled for Checkbox<M> {
    /// How the checkbox is sized in its parent.
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl<M: 'static> Element<M> for Checkbox<M> {
    /// The checkbox's own style.
    fn layout_style(&self) -> Style {
        self.style
    }

    /// The container's size.
    fn measure(&mut self, available: Size, cx: &mut LayoutContext<'_>) -> Size {
        self.build(cx.theme);
        match &mut self.div {
            Some(div) => div.measure(available, cx),
            None => Size::ZERO,
        }
    }

    /// Paints the container.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        self.build(cx.theme);
        if let Some(div) = &mut self.div {
            div.paint(bounds, cx);
        }
    }
}
