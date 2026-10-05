//! Text and icon elements.

use std::borrow::Cow;

use crate::color::Rgba;
use crate::element::{Element, LayoutContext, PaintContext};
use crate::geometry::{Point, Rect, Size};
use crate::style::{Style, Styled};
use crate::text::{FontFamily, FontStyle};
use crate::theme::Theme;

/// How the lines of a text sit horizontally in its bounds.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum TextAlign {
    /// Against the left edge.
    #[default]
    Start,
    /// Centred.
    Center,
    /// Against the right edge.
    End,
}

/// Which colour of the palette a text takes unless it is given one.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Tone {
    /// The ordinary text colour.
    #[default]
    Primary,
    /// The secondary text colour.
    Secondary,
    /// The disabled text colour.
    Disabled,
    /// The accent colour.
    Accent,
    /// The error colour.
    Error,
    /// The warning colour.
    Warning,
}

impl Tone {
    /// The colour of the tone in a theme.
    pub fn color(self, theme: &Theme) -> Rgba {
        match self {
            Self::Primary => theme.palette.text,
            Self::Secondary => theme.palette.text_secondary,
            Self::Disabled => theme.palette.text_disabled,
            Self::Accent => theme.accent,
            Self::Error => theme.palette.error,
            Self::Warning => theme.palette.warning,
        }
    }
}

/// A size of the theme's type scale.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Scale {
    /// Small print.
    Small,
    /// Ordinary text.
    #[default]
    Body,
    /// Headings.
    Large,
}

impl Scale {
    /// The style of the scale in a theme.
    pub fn style(self, theme: &Theme) -> FontStyle {
        match self {
            Self::Small => theme.small(),
            Self::Body => theme.body(),
            Self::Large => theme.large(),
        }
    }
}

/// A run of text, one line unless it contains newlines or is told to wrap.
#[derive(Clone, Debug)]
pub struct Text {
    /// The words.
    content: Cow<'static, str>,
    /// The font and size; the scale's when unset.
    font: Option<FontStyle>,
    /// The size from the type scale.
    scale: Scale,
    /// The colour; the tone's when unset.
    color: Option<Rgba>,
    /// The palette colour used when no colour is set.
    tone: Tone,
    /// Whether lines break at the room offered.
    wrap: bool,
    /// Whether a line too wide for the room ends in an ellipsis.
    truncate: bool,
    /// How lines sit in the bounds.
    align: TextAlign,
    /// How the text is laid out in its parent.
    style: Style,
}

/// A run of text.
pub fn text(content: impl Into<Cow<'static, str>>) -> Text {
    Text {
        content: content.into(),
        font: None,
        scale: Scale::Body,
        color: None,
        tone: Tone::Primary,
        wrap: false,
        truncate: false,
        align: TextAlign::Start,
        style: Style::default(),
    }
}

impl Text {
    /// Sets the font and size.
    pub fn font(mut self, font: FontStyle) -> Self {
        self.font = Some(font);
        self
    }

    /// Sets the size of the interface font.
    pub fn size(mut self, size: f32) -> Self {
        self.font = Some(FontStyle::new(FontFamily::Ui, size));
        self
    }

    /// Sets the colour.
    pub fn color(mut self, color: Rgba) -> Self {
        self.color = Some(color);
        self
    }

    /// Takes the colour of a tone.
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    /// Uses the secondary text colour.
    pub fn secondary(self) -> Self {
        self.tone(Tone::Secondary)
    }

    /// Uses the disabled text colour.
    pub fn disabled(self) -> Self {
        self.tone(Tone::Disabled)
    }

    /// Uses the small size of the type scale.
    pub fn small(mut self) -> Self {
        self.scale = Scale::Small;
        self
    }

    /// Uses the large size of the type scale.
    pub fn large(mut self) -> Self {
        self.scale = Scale::Large;
        self
    }

    /// Breaks lines at the room offered, at spaces where possible.
    pub fn wrap(mut self) -> Self {
        self.wrap = true;
        self
    }

    /// Cuts a line that is too wide short with an ellipsis, and lets a row
    /// squeeze the text.
    pub fn truncate(mut self) -> Self {
        self.truncate = true;
        self.style.flex_shrink = 1.0;
        self
    }

    /// Sets how lines sit horizontally in the bounds.
    pub fn align(mut self, align: TextAlign) -> Self {
        self.align = align;
        self
    }

    /// The font after the theme is applied.
    fn resolved_font(&self, theme: &Theme) -> FontStyle {
        self.font.unwrap_or_else(|| self.scale.style(theme))
    }

    /// The lines to draw in a width, as owned strings.
    fn lines(&self, width: f32, cx: &mut LayoutContext<'_>) -> Vec<String> {
        let font = self.resolved_font(cx.theme);
        if self.wrap {
            let ranges = cx.text.wrap(&self.content, font, width);
            return ranges
                .into_iter()
                .map(|range| self.content[range].to_owned())
                .collect();
        }
        self.content
            .split('\n')
            .map(|line| {
                if self.truncate && width.is_finite() {
                    cx.text.truncate(line, font, width)
                } else {
                    line.to_owned()
                }
            })
            .collect()
    }
}

impl Styled for Text {
    /// How the text is laid out in its parent.
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl<M> Element<M> for Text {
    /// The text's own style: growth, shrinking and alignment in the parent.
    fn layout_style(&self) -> Style {
        self.style
    }

    /// The widest line by the height of all the lines.
    fn measure(&mut self, available: Size, cx: &mut LayoutContext<'_>) -> Size {
        let font = self.resolved_font(cx.theme);
        let width = match self.style.width {
            crate::style::Length::Px(pixels) => pixels,
            _ => available.width,
        };
        let lines = self.lines(width, cx);
        let widest = lines
            .iter()
            .map(|line| cx.text.measure(line, font).width)
            .fold(0.0, f32::max);
        let size = Size::new(widest, lines.len() as f32 * font.line_height);
        match self.style.width {
            crate::style::Length::Px(pixels) => Size::new(pixels, size.height),
            _ => size,
        }
    }

    /// Draws every line in the bounds.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        let font = self.resolved_font(cx.theme);
        let color = self.color.unwrap_or_else(|| self.tone.color(cx.theme));
        let lines = self.lines(bounds.width(), &mut cx.layout());
        for (row, line) in lines.iter().enumerate() {
            let run = cx.shape(line, font);
            let left = match self.align {
                TextAlign::Start => bounds.left(),
                TextAlign::Center => bounds.left() + (bounds.width() - run.width) * 0.5,
                TextAlign::End => bounds.right() - run.width,
            };
            let origin = Point::new(left, bounds.top() + row as f32 * font.line_height);
            cx.draw_run(origin, &run, color);
        }
    }
}

/// A glyph of the icon font drawn in a square.
#[derive(Clone, Copy, Debug)]
pub struct Icon {
    /// The glyph, one of the constants of [`icons`](crate::icons).
    glyph: char,
    /// The side of the square in logical pixels; the theme's body size when unset.
    size: Option<f32>,
    /// The colour; the tone's when unset.
    color: Option<Rgba>,
    /// The palette colour used when no colour is set.
    tone: Tone,
    /// How the icon is laid out in its parent.
    style: Style,
}

/// An icon glyph.
pub fn icon(glyph: char) -> Icon {
    Icon {
        glyph,
        size: None,
        color: None,
        tone: Tone::Primary,
        style: Style::default(),
    }
}

impl Icon {
    /// Sets the side of the square.
    pub fn size(mut self, size: f32) -> Self {
        self.size = Some(size);
        self
    }

    /// Sets the colour.
    pub fn color(mut self, color: Rgba) -> Self {
        self.color = Some(color);
        self
    }

    /// Takes the colour of a tone.
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    /// The font style of the icon in a theme.
    fn font(&self, theme: &Theme) -> FontStyle {
        let size = self.size.unwrap_or(theme.type_scale.body + 1.0);
        theme.icon_font(size).with_line_height(size.round())
    }
}

impl Styled for Icon {
    /// How the icon is laid out in its parent.
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl<M> Element<M> for Icon {
    /// The icon's own style.
    fn layout_style(&self) -> Style {
        self.style
    }

    /// A square of the icon's size.
    fn measure(&mut self, _available: Size, cx: &mut LayoutContext<'_>) -> Size {
        let font = self.font(cx.theme);
        Size::new(font.line_height, font.line_height)
    }

    /// Draws the glyph centred in the bounds.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        let font = self.font(cx.theme);
        let color = self.color.unwrap_or_else(|| self.tone.color(cx.theme));
        let content = self.glyph.to_string();
        let run = cx.shape(&content, font);
        let origin = Point::new(
            bounds.left() + (bounds.width() - run.width) * 0.5,
            bounds.top() + (bounds.height() - run.height) * 0.5,
        );
        cx.draw_run(origin, &run, color);
    }
}
