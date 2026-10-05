//! Text: the embedded interface and icon fonts, shaping and measurement over
//! the `voxel_ui` glyph atlas, per-character carets, wrapping and truncation.
//!
//! Sizes are in logical pixels of em. Glyphs are rasterised at the physical
//! size (em times the display scale factor) so text stays sharp on dense
//! displays, and every advance is divided back by the scale so layout stays in
//! logical pixels. Shaping is one glyph per character with kerning; shaped runs
//! are cached by text and style and swept when unused for a while.

use std::collections::HashMap;
use std::sync::Arc;

use voxel_ui::drawlist::{Atlas, Glyph};

use crate::geometry::Size;

/// The interface font, Inter Regular (SIL Open Font License).
const UI_FONT: &[u8] = include_bytes!("../assets/Inter-Regular.ttf");
/// The bytes of the interface font, for painters that rasterise text themselves.
pub const fn interface_font() -> &'static [u8] {
    UI_FONT
}

/// The icon font, Lucide (ISC license).
const ICON_FONT: &[u8] = include_bytes!("../assets/lucide.ttf");

/// The atlas side the system starts with, large enough that it rarely grows
/// while a frame is recorded.
const ATLAS_EXTENT: u32 = 2048;
/// How many frames a shaped run survives without being asked for.
const RUN_LIFETIME: u64 = 240;
/// How many cached runs trigger a sweep.
const SWEEP_THRESHOLD: usize = 4096;
/// The character that marks truncated text.
const ELLIPSIS: char = '\u{2026}';

/// Which font a run is set in.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum FontFamily {
    /// The interface font.
    #[default]
    Ui,
    /// The Lucide icon font.
    Icon,
}

impl FontFamily {
    /// The index of the family's font in the atlas.
    const fn atlas_index(self) -> usize {
        match self {
            Self::Ui => 0,
            Self::Icon => 1,
        }
    }
}

/// A font, a size and a line height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FontStyle {
    /// The font.
    pub family: FontFamily,
    /// The size of the em in logical pixels.
    pub size: f32,
    /// The height of a line in logical pixels.
    pub line_height: f32,
}

impl FontStyle {
    /// A style whose line is 1.4 ems tall, rounded to a whole pixel.
    pub fn new(family: FontFamily, size: f32) -> Self {
        Self {
            family,
            size,
            line_height: (size * 1.4).round(),
        }
    }

    /// The style with another line height.
    pub fn with_line_height(self, line_height: f32) -> Self {
        Self {
            line_height,
            ..self
        }
    }
}

/// One character placed in a run.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShapedGlyph {
    /// The character.
    pub character: char,
    /// Where the pen is before it, from the start of the run, in logical pixels.
    pub x: f32,
}

/// A line of text with every character positioned.
#[derive(Debug, PartialEq)]
pub struct ShapedRun {
    /// The characters in order.
    pub glyphs: Vec<ShapedGlyph>,
    /// The width of the whole run in logical pixels.
    pub width: f32,
    /// The height of the line box in logical pixels.
    pub height: f32,
    /// The distance from the top of the line box to the baseline.
    pub baseline: f32,
    /// The style the run was shaped in.
    pub style: FontStyle,
    /// The display scale the run was shaped for.
    pub scale: f32,
    /// The byte offset of each character, then the byte length of the text.
    byte_offsets: Vec<usize>,
}

impl ShapedRun {
    /// The size of the line box.
    pub fn size(&self) -> Size {
        Size::new(self.width, self.height)
    }

    /// How many characters the run holds.
    pub fn char_count(&self) -> usize {
        self.glyphs.len()
    }

    /// The x of the caret before character `index`, or after the last one when
    /// `index` is the character count.
    pub fn caret_x(&self, index: usize) -> f32 {
        match self.glyphs.get(index) {
            Some(glyph) => glyph.x,
            None => self.width,
        }
    }

    /// The x of the caret at a byte offset of the text, snapped to the
    /// character it falls in.
    pub fn caret_x_at_byte(&self, byte: usize) -> f32 {
        self.caret_x(self.char_at_byte(byte))
    }

    /// The index of the character that starts at or contains a byte offset.
    pub fn char_at_byte(&self, byte: usize) -> usize {
        let count = self.glyphs.len();
        if byte >= self.byte_offsets[count] {
            return count;
        }
        match self.byte_offsets[..count].binary_search(&byte) {
            Ok(index) => index,
            Err(index) => index.saturating_sub(1),
        }
    }

    /// The byte offset of character `index`, or the text length past the end.
    pub fn byte_of_char(&self, index: usize) -> usize {
        self.byte_offsets[index.min(self.glyphs.len())]
    }

    /// The character index of the caret nearest an x measured from the start of
    /// the run.
    pub fn char_at_x(&self, x: f32) -> usize {
        let count = self.glyphs.len();
        for index in 0..count {
            let left = self.glyphs[index].x;
            let right = self.caret_x(index + 1);
            if x < (left + right) * 0.5 {
                return index;
            }
        }
        count
    }

    /// The byte offset of the caret nearest an x measured from the start of the
    /// run.
    pub fn byte_at_x(&self, x: f32) -> usize {
        self.byte_of_char(self.char_at_x(x))
    }
}

/// What identifies a style in the cache.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
struct StyleKey {
    /// The font.
    family: FontFamily,
    /// The bits of the size.
    size: u32,
    /// The bits of the line height.
    line_height: u32,
}

impl StyleKey {
    /// The key of a style.
    fn new(style: FontStyle) -> Self {
        Self {
            family: style.family,
            size: style.size.to_bits(),
            line_height: style.line_height.to_bits(),
        }
    }
}

/// A cached run and the frame it was last used in.
struct Cached {
    /// The run.
    run: Arc<ShapedRun>,
    /// The frame it was last asked for.
    used: u64,
}

/// The fonts, the glyph atlas and the shaped-run cache.
pub struct TextSystem {
    /// The glyph atlas the draw list samples.
    atlas: Atlas,
    /// The display scale factor runs are shaped for.
    scale: f32,
    /// The cached runs by style, then text.
    cache: HashMap<StyleKey, HashMap<Box<str>, Cached>>,
    /// How many runs are cached.
    cached: usize,
    /// The frame counter.
    frame: u64,
    /// Whether the interface font loaded.
    ui_loaded: bool,
    /// Whether the icon font loaded.
    icons_loaded: bool,
}

impl TextSystem {
    /// A system holding the embedded interface and icon fonts at scale one.
    pub fn new() -> Self {
        let mut atlas = Atlas::with_extent(ATLAS_EXTENT);
        let ui_loaded = atlas.load(UI_FONT.to_vec());
        let icons_loaded = ui_loaded && atlas.add_font(ICON_FONT.to_vec()).is_some();
        Self {
            atlas,
            scale: 1.0,
            cache: HashMap::new(),
            cached: 0,
            frame: 0,
            ui_loaded,
            icons_loaded,
        }
    }

    /// Whether both embedded fonts loaded.
    pub fn fonts_loaded(&self) -> bool {
        self.ui_loaded && self.icons_loaded
    }

    /// The display scale factor.
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// Shapes for a new display scale factor, dropping cached runs when it
    /// changes.
    pub fn set_scale(&mut self, scale: f32) {
        let scale = if scale > 0.0 { scale } else { 1.0 };
        if (scale - self.scale).abs() > f32::EPSILON {
            self.scale = scale;
            self.cache.clear();
            self.cached = 0;
        }
    }

    /// The atlas.
    pub fn atlas(&self) -> &Atlas {
        &self.atlas
    }

    /// The atlas, for the draw list to rasterise glyphs into.
    pub fn atlas_mut(&mut self) -> &mut Atlas {
        &mut self.atlas
    }

    /// Starts a frame, sweeping runs that have gone unused when the cache is large.
    pub fn begin_frame(&mut self) {
        self.frame += 1;
        if self.cached < SWEEP_THRESHOLD {
            return;
        }
        let oldest = self.frame.saturating_sub(RUN_LIFETIME);
        let mut kept = 0;
        for runs in self.cache.values_mut() {
            runs.retain(|_, entry| entry.used >= oldest);
            kept += runs.len();
        }
        self.cache.retain(|_, runs| !runs.is_empty());
        self.cached = kept;
    }

    /// The physical pixel height the atlas rasterises a style at.
    pub fn physical_height(&self, style: FontStyle) -> f32 {
        self.atlas
            .pixel_height_for_em(style.family.atlas_index(), style.size * self.scale)
    }

    /// The glyph of a character in a style, rasterised on first use.
    pub fn glyph(&mut self, character: char, style: FontStyle) -> Option<Glyph> {
        let height = self.physical_height(style);
        self.atlas
            .glyph_in(style.family.atlas_index(), u32::from(character), height)
    }

    /// Shapes text in a style, reusing the cached run when there is one.
    pub fn shape(&mut self, text: &str, style: FontStyle) -> Arc<ShapedRun> {
        let key = StyleKey::new(style);
        let frame = self.frame;
        if let Some(entry) = self.cache.get_mut(&key).and_then(|runs| runs.get_mut(text)) {
            entry.used = frame;
            return entry.run.clone();
        }
        let run = Arc::new(self.shape_uncached(text, style));
        self.cache.entry(key).or_default().insert(
            text.into(),
            Cached {
                run: run.clone(),
                used: frame,
            },
        );
        self.cached += 1;
        run
    }

    /// Shapes text without touching the cache.
    fn shape_uncached(&mut self, text: &str, style: FontStyle) -> ShapedRun {
        let font = style.family.atlas_index();
        let height = self.physical_height(style);
        let scale = self.scale;
        let metrics = self.atlas.face_in(font, height);
        let mut glyphs = Vec::with_capacity(text.len());
        let mut byte_offsets = Vec::with_capacity(text.len() + 1);
        let mut pen = 0.0_f32;
        let mut characters = text.chars().peekable();
        let mut byte = 0;
        while let Some(character) = characters.next() {
            glyphs.push(ShapedGlyph {
                character,
                x: pen / scale,
            });
            byte_offsets.push(byte);
            byte += character.len_utf8();
            let advance = self
                .atlas
                .glyph_in(font, u32::from(character), height)
                .map_or(0.0, |glyph| glyph.advance);
            pen += advance;
            if let Some(next) = characters.peek() {
                pen += self
                    .atlas
                    .kerning_in(font, u32::from(character), u32::from(*next), height);
            }
        }
        byte_offsets.push(byte);
        let content = (metrics.ascent + metrics.descent) / scale;
        let baseline = ((style.line_height - content) * 0.5 + metrics.ascent / scale).round();
        ShapedRun {
            glyphs,
            width: pen / scale,
            height: style.line_height,
            baseline,
            style,
            scale,
            byte_offsets,
        }
    }

    /// The width and line height of text in a style.
    pub fn measure(&mut self, text: &str, style: FontStyle) -> Size {
        let run = self.shape(text, style);
        run.size()
    }

    /// The text cut to fit `max_width`, ending in an ellipsis when it was cut.
    pub fn truncate(&mut self, text: &str, style: FontStyle, max_width: f32) -> String {
        let run = self.shape(text, style);
        if run.width <= max_width {
            return text.to_owned();
        }
        let ellipsis = self.measure(&ELLIPSIS.to_string(), style).width;
        let room = max_width - ellipsis;
        let mut keep = 0;
        while keep < run.char_count() && run.caret_x(keep + 1) <= room {
            keep += 1;
        }
        let mut cut = text[..run.byte_of_char(keep)].trim_end().to_owned();
        cut.push(ELLIPSIS);
        cut
    }

    /// Breaks text into lines no wider than `max_width`, at spaces where
    /// possible and inside a word that is wider than a line. Newlines always
    /// break. Each line is a byte range of the text, without its trailing space
    /// or newline.
    pub fn wrap(
        &mut self,
        text: &str,
        style: FontStyle,
        max_width: f32,
    ) -> Vec<std::ops::Range<usize>> {
        let mut lines = Vec::new();
        let mut start = 0;
        for paragraph in text.split('\n') {
            let end = start + paragraph.len();
            self.wrap_paragraph(text, start..end, style, max_width, &mut lines);
            start = end + 1;
        }
        lines
    }

    /// Wraps one paragraph, appending its lines.
    fn wrap_paragraph(
        &mut self,
        text: &str,
        span: std::ops::Range<usize>,
        style: FontStyle,
        max_width: f32,
        lines: &mut Vec<std::ops::Range<usize>>,
    ) {
        let paragraph = &text[span.clone()];
        if paragraph.is_empty() || !max_width.is_finite() {
            lines.push(span);
            return;
        }
        let run = self.shape(paragraph, style);
        let count = run.char_count();
        let mut line_start = 0;
        while line_start < count {
            let origin = run.caret_x(line_start);
            let mut fit = line_start;
            let mut last_space = None;
            while fit < count && run.caret_x(fit + 1) - origin <= max_width {
                if run.glyphs[fit].character == ' ' {
                    last_space = Some(fit);
                }
                fit += 1;
            }
            if fit >= count {
                lines.push(span.start + run.byte_of_char(line_start)..span.end);
                return;
            }
            let (end, next) = match last_space {
                _ if run.glyphs[fit].character == ' ' && fit > line_start => (fit, fit + 1),
                Some(space) if space > line_start => (space, space + 1),
                _ if fit > line_start => (fit, fit),
                _ => (line_start + 1, line_start + 1),
            };
            lines.push(
                span.start + run.byte_of_char(line_start)..span.start + run.byte_of_char(end),
            );
            line_start = next;
        }
    }
}

impl Default for TextSystem {
    /// A system with the embedded fonts.
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The interface style used throughout the tests.
    fn body() -> FontStyle {
        FontStyle::new(FontFamily::Ui, 13.0)
    }

    /// Both embedded fonts parse.
    #[test]
    fn embedded_fonts_load() {
        let system = TextSystem::new();
        assert!(system.fonts_loaded());
        assert_eq!(system.atlas().font_count(), 2);
    }

    /// Text has a width that grows with its length and a fixed line height.
    #[test]
    fn measure_grows_with_text() {
        let mut system = TextSystem::new();
        let short = system.measure("ab", body());
        let long = system.measure("abcdef", body());
        assert!(short.width > 0.0);
        assert!(long.width > short.width * 2.0);
        assert_eq!(short.height, 18.0);
        assert_eq!(long.height, 18.0);
    }

    /// The carets run from zero to the width, one per character plus the end.
    #[test]
    fn carets_span_the_run() {
        let mut system = TextSystem::new();
        let run = system.shape("Hello", body());
        assert_eq!(run.char_count(), 5);
        assert_eq!(run.caret_x(0), 0.0);
        assert_eq!(run.caret_x(5), run.width);
        for index in 0..5 {
            assert!(run.caret_x(index + 1) > run.caret_x(index));
        }
    }

    /// Positions map back to the nearest caret, including byte offsets of
    /// multi-byte characters.
    #[test]
    fn hit_testing_finds_nearest_caret() {
        let mut system = TextSystem::new();
        let run = system.shape("aéb", body());
        assert_eq!(run.char_count(), 3);
        assert_eq!(run.byte_of_char(0), 0);
        assert_eq!(run.byte_of_char(1), 1);
        assert_eq!(run.byte_of_char(2), 3);
        assert_eq!(run.byte_of_char(3), 4);
        assert_eq!(run.char_at_x(-5.0), 0);
        assert_eq!(run.char_at_x(run.width + 5.0), 3);
        let middle = (run.caret_x(1) + run.caret_x(2)) * 0.5;
        assert_eq!(run.char_at_x(middle - 0.1), 1);
        assert_eq!(run.char_at_x(middle + 0.1), 2);
        assert_eq!(run.char_at_byte(3), 2);
        assert_eq!(run.char_at_byte(2), 1);
        assert_eq!(run.byte_at_x(run.width), 4);
    }

    /// The cache returns the same run for the same text and style.
    #[test]
    fn shaped_runs_are_cached() {
        let mut system = TextSystem::new();
        let first = system.shape("cached", body());
        let second = system.shape("cached", body());
        assert!(Arc::ptr_eq(&first, &second));
        let other = system.shape("cached", FontStyle::new(FontFamily::Ui, 20.0));
        assert!(!Arc::ptr_eq(&first, &other));
    }

    /// A higher scale keeps logical widths close while rasterising larger.
    #[test]
    fn scale_keeps_logical_metrics() {
        let mut system = TextSystem::new();
        let one = system.measure("Inspector", body()).width;
        system.set_scale(2.0);
        let two = system.measure("Inspector", body()).width;
        assert!((one - two).abs() < one * 0.04, "{one} vs {two}");
        assert!(system.physical_height(body()) > 0.0);
    }

    /// Icon glyphs exist in the icon font and have an advance.
    #[test]
    fn icon_glyphs_resolve() {
        let mut system = TextSystem::new();
        let style = FontStyle::new(FontFamily::Icon, 14.0);
        let glyph = system.glyph(crate::icons::FOLDER, style);
        let found = glyph.is_some_and(|glyph| glyph.advance > 0.0 && glyph.size.x > 0.0);
        assert!(found);
        let width = system.measure(&crate::icons::PLUS.to_string(), style).width;
        assert!(width > 4.0);
    }

    /// Truncation ends in an ellipsis and fits the width.
    #[test]
    fn truncate_fits_width() {
        let mut system = TextSystem::new();
        let text = "a very long label that will not fit";
        let full = system.measure(text, body()).width;
        assert_eq!(system.truncate(text, body(), full + 1.0), text);
        let cut = system.truncate(text, body(), 60.0);
        assert!(cut.ends_with(ELLIPSIS));
        assert!(system.measure(&cut, body()).width <= 60.5);
    }

    /// Wrapping breaks at spaces, keeps newlines and splits oversize words.
    #[test]
    fn wrap_breaks_lines() {
        let mut system = TextSystem::new();
        let text = "alpha beta gamma\ndelta";
        let wide = system.wrap(text, body(), 1000.0);
        assert_eq!(wide.len(), 2);
        assert_eq!(&text[wide[0].clone()], "alpha beta gamma");
        assert_eq!(&text[wide[1].clone()], "delta");
        let alpha = system.measure("alpha beta", body()).width + 1.0;
        let narrow = system.wrap(text, body(), alpha);
        assert_eq!(&text[narrow[0].clone()], "alpha beta");
        assert_eq!(&text[narrow[1].clone()], "gamma");
        let tiny = system.wrap("abcdefghij", body(), 20.0);
        assert!(tiny.len() > 1);
        let joined: String = tiny
            .iter()
            .map(|range| &"abcdefghij"[range.clone()])
            .collect();
        assert_eq!(joined, "abcdefghij");
    }

    /// Empty text still has a line height and no glyphs.
    #[test]
    fn empty_text_has_height() {
        let mut system = TextSystem::new();
        let size = system.measure("", body());
        assert_eq!(size.width, 0.0);
        assert_eq!(size.height, 18.0);
        assert_eq!(system.wrap("", body(), 50.0), vec![0..0]);
    }
}
