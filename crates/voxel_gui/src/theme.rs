//! Design tokens: the palette, the sizes and the type scale every widget reads.
//!
//! The dark editor look: the amber accent by default and the blue one on
//! request, with one frame padding, spacing and rounding for every widget.

use crate::color::Rgba;
use crate::geometry::Edges;
use crate::text::{FontFamily, FontStyle};

/// The named colours the whole editor is painted from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    /// The area around the viewport.
    pub viewport_surround: Rgba,
    /// The window background.
    pub window_background: Rgba,
    /// A panel body.
    pub panel_background: Rgba,
    /// A title bar, tab strip or menu bar.
    pub title_bar: Rgba,
    /// The selected tab.
    pub active_tab: Rgba,
    /// An input field or button at rest.
    pub input_field: Rgba,
    /// An input field or button under the pointer.
    pub input_hovered: Rgba,
    /// An input field or button pressed.
    pub input_active: Rgba,
    /// Borders and separators.
    pub border: Rgba,
    /// Ordinary text.
    pub text: Rgba,
    /// Secondary text.
    pub text_secondary: Rgba,
    /// Disabled text.
    pub text_disabled: Rgba,
    /// The amber accent.
    pub accent: Rgba,
    /// The blue accent.
    pub accent_blue: Rgba,
    /// The x axis.
    pub axis_x: Rgba,
    /// The y axis.
    pub axis_y: Rgba,
    /// The z axis.
    pub axis_z: Rgba,
    /// A warning.
    pub warning: Rgba,
    /// An error.
    pub error: Rgba,
}

impl Palette {
    /// The dark editor palette.
    pub const fn dark() -> Self {
        Self {
            viewport_surround: Rgba::hex(0x141416),
            window_background: Rgba::hex(0x1B1B1E),
            panel_background: Rgba::hex(0x212125),
            title_bar: Rgba::hex(0x26262B),
            active_tab: Rgba::hex(0x2E2E35),
            input_field: Rgba::hex(0x2A2A2F),
            input_hovered: Rgba::hex(0x32323A),
            input_active: Rgba::hex(0x3A3A44),
            border: Rgba::hex(0x34343C),
            text: Rgba::hex(0xD6D6DA),
            text_secondary: Rgba::hex(0x9A9AA2),
            text_disabled: Rgba::hex(0x66666E),
            accent: Rgba::hex(0xD99A4E),
            accent_blue: Rgba::hex(0x5A82B8),
            axis_x: Rgba::hex(0xD1544F),
            axis_y: Rgba::hex(0x7BB04A),
            axis_z: Rgba::hex(0x4A82D1),
            warning: Rgba::hex(0xD9A441),
            error: Rgba::hex(0xD1544F),
        }
    }
}

impl Default for Palette {
    /// The dark editor palette.
    fn default() -> Self {
        Self::dark()
    }
}

/// Which accent colour highlights selections and focus.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Accent {
    /// The amber accent.
    #[default]
    Amber,
    /// The blue accent.
    Blue,
}

/// The pixel sizes and distances widgets are built from, in logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    /// The rounding of frames, buttons and popups.
    pub radius: f32,
    /// The width of borders and separators.
    pub border: f32,
    /// The padding inside a frame such as a button or a field.
    pub frame_padding: Edges,
    /// The gap between items in a row or column.
    pub item_spacing: f32,
    /// The padding inside a window or panel.
    pub panel_padding: f32,
    /// The indent of one tree level.
    pub indent: f32,
    /// The width of a scrollbar.
    pub scrollbar: f32,
    /// The smallest length of a scrollbar thumb.
    pub scrollbar_thumb_min: f32,
    /// The side of a checkbox box.
    pub checkbox: f32,
    /// The width of the grab area of a sash.
    pub sash_hit: f32,
    /// How many logical pixels one wheel line scrolls.
    pub wheel_line: f32,
    /// How long the pointer rests before a tooltip shows, in milliseconds.
    pub tooltip_delay_ms: u64,
    /// How far the pointer moves before a press becomes a drag.
    pub drag_threshold: f32,
}

impl Default for Metrics {
    /// The metrics of the C++ editor's style.
    fn default() -> Self {
        Self {
            radius: 2.0,
            border: 1.0,
            frame_padding: Edges::symmetric(6.0, 3.0),
            item_spacing: 6.0,
            panel_padding: 6.0,
            indent: 14.0,
            scrollbar: 10.0,
            scrollbar_thumb_min: 20.0,
            checkbox: 14.0,
            sash_hit: 6.0,
            wheel_line: 40.0,
            tooltip_delay_ms: 500,
            drag_threshold: 4.0,
        }
    }
}

/// The type scale: font sizes in logical pixels of em.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TypeScale {
    /// Small print such as status text and captions.
    pub small: f32,
    /// Ordinary text.
    pub body: f32,
    /// Headings.
    pub large: f32,
    /// The ratio of a line's height to its font size.
    pub line_height: f32,
}

impl Default for TypeScale {
    /// Thirteen pixels of body text.
    fn default() -> Self {
        Self {
            small: 11.0,
            body: 13.0,
            large: 16.0,
            line_height: 1.4,
        }
    }
}

/// Everything a widget reads to paint itself.
#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    /// The named colours.
    pub palette: Palette,
    /// The accent in use.
    pub accent_choice: Accent,
    /// The accent colour of [`Theme::accent_choice`].
    pub accent: Rgba,
    /// The fill behind selected text and selected rows.
    pub selection: Rgba,
    /// The sizes and distances.
    pub metrics: Metrics,
    /// The font sizes.
    pub type_scale: TypeScale,
}

impl Theme {
    /// The dark theme with an accent.
    pub fn dark(accent: Accent) -> Self {
        let palette = Palette::dark();
        let colour = match accent {
            Accent::Amber => palette.accent,
            Accent::Blue => palette.accent_blue,
        };
        Self {
            palette,
            accent_choice: accent,
            accent: colour,
            selection: colour.with_alpha(96.0 / 255.0),
            metrics: Metrics::default(),
            type_scale: TypeScale::default(),
        }
    }

    /// The same theme with its accent changed.
    pub fn with_accent(&self, accent: Accent) -> Self {
        Self {
            metrics: self.metrics,
            type_scale: self.type_scale,
            ..Self::dark(accent)
        }
    }

    /// The accent at a fraction of its opacity.
    pub fn accent_alpha(&self, alpha: f32) -> Rgba {
        self.accent.alpha(alpha)
    }

    /// The style of ordinary text.
    pub fn body(&self) -> FontStyle {
        self.font(self.type_scale.body)
    }

    /// The style of small text.
    pub fn small(&self) -> FontStyle {
        self.font(self.type_scale.small)
    }

    /// The style of large text.
    pub fn large(&self) -> FontStyle {
        self.font(self.type_scale.large)
    }

    /// The style of the interface font at a size.
    pub fn font(&self, size: f32) -> FontStyle {
        FontStyle::new(FontFamily::Ui, size)
    }

    /// The style of the icon font at a size.
    pub fn icon_font(&self, size: f32) -> FontStyle {
        FontStyle::new(FontFamily::Icon, size)
    }

    /// The height of a line of text at a font size.
    pub fn line_height(&self, size: f32) -> f32 {
        (size * self.type_scale.line_height).round()
    }

    /// The height of a single-line control: a line of body text in a frame.
    pub fn control_height(&self) -> f32 {
        self.line_height(self.type_scale.body) + self.metrics.frame_padding.vertical()
    }
}

impl Default for Theme {
    /// The dark theme with the amber accent.
    fn default() -> Self {
        Self::dark(Accent::Amber)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The blue accent replaces the amber one and the selection follows it.
    #[test]
    fn accent_switch_changes_selection() {
        let amber = Theme::dark(Accent::Amber);
        let blue = amber.with_accent(Accent::Blue);
        assert_eq!(amber.accent, Palette::dark().accent);
        assert_eq!(blue.accent, Palette::dark().accent_blue);
        assert_eq!(blue.selection.r, blue.accent.r);
        assert_ne!(amber.selection, blue.selection);
    }

    /// A control is a line of text plus its vertical padding.
    #[test]
    fn control_height_adds_padding() {
        let theme = Theme::default();
        assert_eq!(theme.control_height(), 18.0 + 6.0);
    }
}
