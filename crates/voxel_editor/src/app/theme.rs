//! The look of the interface as the user's settings choose it: the accent, the
//! size of the text and the display scale, applied to the toolkit's theme.
//!
//! The palette itself is the toolkit's dark palette; the C++ editor's
//! `theme.cpp` values live there.

use voxel_gui::{Accent, Theme, TypeScale};

use super::settings::{AccentColor, UserSettings};

/// The font size, in points, at which the toolkit's type scale is drawn as it
/// is declared.
pub const REFERENCE_FONT_SIZE: f32 = 15.0;
/// The smallest font size the editor draws.
pub const MIN_FONT_SIZE: f32 = 9.0;
/// The largest font size the editor draws.
pub const MAX_FONT_SIZE: f32 = 28.0;
/// The smallest display scale a setting can ask for.
pub const MIN_DISPLAY_SCALE: f32 = 0.5;
/// The largest display scale a setting can ask for.
pub const MAX_DISPLAY_SCALE: f32 = 4.0;
/// The display scales the settings offer; zero follows the display.
pub const SCALE_CHOICES: [f32; 6] = [0.0, 1.0, 1.25, 1.5, 1.75, 2.0];
/// The font sizes the settings offer, in points.
pub const FONT_CHOICES: [f32; 8] = [12.0, 13.0, 14.0, 15.0, 16.0, 17.0, 18.0, 20.0];

/// The toolkit accent of a setting.
pub const fn accent_of(color: AccentColor) -> Accent {
    match color {
        AccentColor::Amber => Accent::Amber,
        AccentColor::Blue => Accent::Blue,
    }
}

/// The theme the settings ask for: the dark palette with the chosen accent and
/// a type scale grown or shrunk by the font size.
pub fn theme_for(settings: &UserSettings) -> Theme {
    let mut theme = Theme::dark(accent_of(settings.accent));
    let factor = settings.font_size.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE) / REFERENCE_FONT_SIZE;
    let base = TypeScale::default();
    theme.type_scale = TypeScale {
        small: (base.small * factor).round(),
        body: (base.body * factor).round(),
        large: (base.large * factor).round(),
        line_height: base.line_height,
    };
    theme
}

/// The scale the interface is drawn at: the setting when it asks for one, the
/// display's own otherwise.
pub fn effective_scale(settings: &UserSettings, display_scale: f32) -> f32 {
    let wanted = if settings.display_scale > 0.0 {
        settings.display_scale
    } else {
        display_scale
    };
    if wanted.is_finite() {
        wanted.clamp(MIN_DISPLAY_SCALE, MAX_DISPLAY_SCALE)
    } else {
        1.0
    }
}

/// The words for a display scale choice.
pub fn scale_label(scale: f32) -> String {
    if scale <= 0.0 {
        "Follow the display".to_owned()
    } else {
        format!("{:.0}%", scale * 100.0)
    }
}

/// The words for a font size choice.
pub fn font_label(size: f32) -> String {
    format!("{size:.0} pt")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The reference font size leaves the toolkit's scale as declared.
    #[test]
    fn reference_size_is_the_declared_scale() {
        let settings = UserSettings {
            font_size: REFERENCE_FONT_SIZE,
            ..UserSettings::default()
        };
        assert_eq!(theme_for(&settings).type_scale, TypeScale::default());
    }

    /// A larger font grows every size and a wild one is held in range.
    #[test]
    fn font_size_scales_the_type_scale() {
        let mut settings = UserSettings {
            font_size: 20.0,
            ..UserSettings::default()
        };
        let large = theme_for(&settings).type_scale;
        assert!(large.body > TypeScale::default().body);
        assert!(large.small > TypeScale::default().small);
        settings.font_size = 1000.0;
        let capped = theme_for(&settings).type_scale;
        settings.font_size = MAX_FONT_SIZE;
        assert_eq!(capped, theme_for(&settings).type_scale);
    }

    /// The accent setting picks the toolkit accent.
    #[test]
    fn accent_follows_the_setting() {
        let mut settings = UserSettings {
            accent: AccentColor::Blue,
            ..UserSettings::default()
        };
        let blue = theme_for(&settings);
        settings.accent = AccentColor::Amber;
        let amber = theme_for(&settings);
        assert_eq!(blue.accent_choice, Accent::Blue);
        assert_ne!(blue.accent, amber.accent);
    }

    /// A scale setting overrides the display, zero follows it and nonsense
    /// is held in range.
    #[test]
    fn display_scale_overrides_the_display() {
        let mut settings = UserSettings::default();
        assert!((effective_scale(&settings, 1.5) - 1.5).abs() < 1e-6);
        settings.display_scale = 2.0;
        assert!((effective_scale(&settings, 1.5) - 2.0).abs() < 1e-6);
        settings.display_scale = 0.0;
        assert!((effective_scale(&settings, f32::NAN) - 1.0).abs() < 1e-6);
        assert!((effective_scale(&settings, 40.0) - MAX_DISPLAY_SCALE).abs() < 1e-6);
    }

    /// Every choice has words.
    #[test]
    fn choices_are_labelled() {
        assert_eq!(scale_label(0.0), "Follow the display");
        assert_eq!(scale_label(1.5), "150%");
        assert_eq!(font_label(15.0), "15 pt");
        assert_eq!(SCALE_CHOICES.len(), 6);
    }
}
