//! The draw data a tree emits: a glyph atlas rasterised on demand from a
//! TrueType font, and a painter that records every draw call as vertices,
//! indices and commands for a renderer to replay.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use bytemuck::{Pod, Zeroable};
use voxel_math::select_max;

use crate::geometry::{Color, Rect, Vec2};
use crate::painter::{FontMetrics, Painter};
use crate::truetype::Font;

/// The width and height the atlas starts at.
const INITIAL_EXTENT: u32 = 512;
/// The most the atlas grows to.
const MAXIMUM_EXTENT: u32 = 4096;
/// The gap between packed glyphs.
const PADDING: u32 = 1;
/// The side of the opaque block solid fills sample.
const WHITE_EXTENT: u32 = 4;
/// How far a rounded rectangle's quad extends past the rectangle, for its edge.
const SDF_BLEED: f32 = 1.5;

/// How the interface shader reads a vertex.
pub mod mode {
    /// A textured quad.
    pub const TEXTURED: u32 = 0;
    /// A rounded rectangle, filled, with per-corner radii and an optional
    /// border of its own colour inside the edge.
    pub const ROUNDED_FILL: u32 = 1;
    /// A rounded rectangle's outline.
    pub const ROUNDED_STROKE: u32 = 2;
    /// Glyph coverage.
    pub const GLYPH: u32 = 3;
}

/// One vertex of the interface, 64 bytes with no padding so a slice of them
/// casts to the renderer's vertex of the same layout.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct Vertex {
    /// The position in pixels.
    pub position: [f32; 2],
    /// The texture coordinate.
    pub uv: [f32; 2],
    /// The centre of the rectangle the vertex belongs to.
    pub rect_center: [f32; 2],
    /// Half the size of that rectangle.
    pub rect_half: [f32; 2],
    /// The tint, red in the lowest byte.
    pub color: u32,
    /// The corner radii clockwise from the top left: top left, top right,
    /// bottom right, bottom left.
    pub radii: [f32; 4],
    /// The border width: the outline of [`mode::ROUNDED_STROKE`], or the border
    /// of [`mode::ROUNDED_FILL`] when above zero.
    pub stroke: f32,
    /// The colour of the border of [`mode::ROUNDED_FILL`], red in the lowest
    /// byte.
    pub border_color: u32,
    /// A value of [`mode`].
    pub mode: u32,
}

/// A run of indices under one clip and texture.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Command {
    /// The first index.
    pub first_index: u32,
    /// How many indices.
    pub index_count: u32,
    /// The clip as left, top, right, bottom.
    pub clip: [f32; 4],
    /// The texture, or zero for the atlas.
    pub texture: u64,
}

/// One rasterised glyph.
#[derive(Clone, Copy, Debug)]
pub struct Glyph {
    /// The region of the atlas, normalised.
    pub uv: Rect,
    /// The offset of the bitmap from the pen at the baseline, down.
    pub offset: Vec2,
    /// The size of the bitmap in pixels.
    pub size: Vec2,
    /// How far the pen moves in pixels.
    pub advance: f32,
}

/// One font of the atlas with its vertical metrics in font units.
struct Face {
    /// The parsed font.
    font: Font,
    /// The ascent in font units.
    ascent: f32,
    /// The descent in font units.
    descent: f32,
    /// The line gap in font units.
    line_gap: f32,
}

impl Face {
    /// Wraps a parsed font with its metrics.
    fn new(font: Font) -> Self {
        let (ascent, descent, gap) = font.vertical_metrics();
        Self {
            font,
            ascent: ascent as f32,
            descent: descent as f32,
            line_gap: gap as f32,
        }
    }

    /// The vertical metrics at a pixel height.
    fn metrics(&self, size: f32) -> FontMetrics {
        let scale = self.font.scale_for_pixel_height(size);
        FontMetrics {
            ascent: self.ascent * scale,
            descent: -self.descent * scale,
            line_height: (self.ascent - self.descent + self.line_gap) * scale,
        }
    }
}

/// The decoded code points of UTF-8, skipping invalid lead bytes and stopping
/// at a truncated sequence.
pub fn decode_utf8(text: &[u8]) -> Vec<u32> {
    let mut out = Vec::with_capacity(text.len());
    let mut index = 0;
    while index < text.len() {
        let lead = text[index];
        let (extra, mut code) = if lead & 0x80 == 0 {
            (0, u32::from(lead))
        } else if lead & 0xE0 == 0xC0 {
            (1, u32::from(lead & 0x1F))
        } else if lead & 0xF0 == 0xE0 {
            (2, u32::from(lead & 0x0F))
        } else if lead & 0xF8 == 0xF0 {
            (3, u32::from(lead & 0x07))
        } else {
            index += 1;
            continue;
        };
        if index + extra >= text.len() {
            break;
        }
        for step in 1..=extra {
            code = (code << 6) | u32::from(text[index + step] & 0x3F);
        }
        out.push(code);
        index += extra + 1;
    }
    out
}

/// A growing RGBA glyph atlas holding glyphs of one or more fonts.
pub struct Atlas {
    /// The fonts glyphs come from; the first is the one [`Atlas::load`] sets.
    faces: Vec<Face>,
    /// The width and height.
    extent: u32,
    /// The RGBA pixels.
    pixels: Vec<u8>,
    /// The glyphs rasterised so far, by font, code point and size in quarter
    /// pixels.
    glyphs: HashMap<(usize, u32, u32), Glyph>,
    /// The x of the next glyph on the shelf.
    pen_x: u32,
    /// The y of the shelf.
    pen_y: u32,
    /// The height of the shelf.
    row_height: u32,
    /// Whether the pixels changed since they were last taken.
    dirty: bool,
}

impl Atlas {
    /// An atlas holding only the white block solid fills sample.
    pub fn new() -> Self {
        Self::with_extent(INITIAL_EXTENT)
    }

    /// An atlas of `extent` pixels a side, clamped to the supported range,
    /// holding only the white block solid fills sample. A large start keeps the
    /// atlas from growing, which moves every glyph, while a frame is recorded.
    pub fn with_extent(extent: u32) -> Self {
        let extent = extent.clamp(INITIAL_EXTENT, MAXIMUM_EXTENT);
        let mut atlas = Self {
            faces: Vec::new(),
            extent,
            pixels: vec![0; (extent * extent * 4) as usize],
            glyphs: HashMap::new(),
            pen_x: 0,
            pen_y: 0,
            row_height: 0,
            dirty: true,
        };
        if let Some((x, y)) = atlas.reserve(WHITE_EXTENT, WHITE_EXTENT) {
            for row in 0..WHITE_EXTENT {
                for column in 0..WHITE_EXTENT {
                    let at = (((y + row) * atlas.extent + x + column) * 4) as usize;
                    atlas.pixels[at..at + 4].fill(255);
                }
            }
        }
        atlas
    }

    /// Loads a font as the first one, forgetting every glyph; false when the
    /// bytes are not a usable font. Fonts added after it are kept.
    pub fn load(&mut self, bytes: Vec<u8>) -> bool {
        let Some(font) = Font::parse(bytes) else {
            return false;
        };
        let face = Face::new(font);
        if self.faces.is_empty() {
            self.faces.push(face);
        } else {
            self.faces[0] = face;
        }
        self.glyphs.retain(|key, _| key.0 != 0);
        true
    }

    /// Adds a font and returns its index, or `None` when the bytes are not a
    /// usable font.
    pub fn add_font(&mut self, bytes: Vec<u8>) -> Option<usize> {
        let font = Font::parse(bytes)?;
        self.faces.push(Face::new(font));
        Some(self.faces.len() - 1)
    }

    /// How many fonts are loaded.
    pub fn font_count(&self) -> usize {
        self.faces.len()
    }

    /// The pixel height at which a font's em is `em` pixels, which is what
    /// [`Atlas::glyph_in`] and [`Atlas::face_in`] take as a size.
    pub fn pixel_height_for_em(&self, font: usize, em: f32) -> f32 {
        let Some(face) = self.faces.get(font) else {
            return em;
        };
        em * (face.ascent - face.descent) / face.font.units_per_em() as f32
    }

    /// Whether a font is loaded.
    pub fn loaded(&self) -> bool {
        !self.faces.is_empty()
    }

    /// The vertical metrics at a size, or an estimate with no font.
    pub fn face(&self, size: f32) -> FontMetrics {
        self.face_in(0, size)
    }

    /// The vertical metrics of a font at a pixel height, or an estimate when
    /// the font does not exist.
    pub fn face_in(&self, font: usize, size: f32) -> FontMetrics {
        match self.faces.get(font) {
            Some(face) => face.metrics(size),
            None => FontMetrics {
                ascent: size * 0.8,
                descent: size * 0.2,
                line_height: size * 1.25,
            },
        }
    }

    /// Finds room for a glyph, growing the atlas when needed.
    fn reserve(&mut self, width: u32, height: u32) -> Option<(u32, u32)> {
        loop {
            if self.pen_x + width + PADDING <= self.extent {
                let at = (self.pen_x, self.pen_y);
                self.pen_x += width + PADDING;
                self.row_height = self.row_height.max(height + PADDING);
                return Some(at);
            }
            if self.pen_y + self.row_height + height + PADDING <= self.extent {
                self.pen_x = 0;
                self.pen_y += self.row_height;
                self.row_height = 0;
                continue;
            }
            if self.extent >= MAXIMUM_EXTENT {
                return None;
            }
            let grown = self.extent * 2;
            let mut pixels = vec![0_u8; (grown * grown * 4) as usize];
            for row in 0..self.extent {
                let from = (row * self.extent * 4) as usize;
                let to = (row * grown * 4) as usize;
                let length = (self.extent * 4) as usize;
                pixels[to..to + length].copy_from_slice(&self.pixels[from..from + length]);
            }
            let ratio = self.extent as f32 / grown as f32;
            for glyph in self.glyphs.values_mut() {
                glyph.uv.position = glyph.uv.position * ratio;
                glyph.uv.size = glyph.uv.size * ratio;
            }
            self.pixels = pixels;
            self.extent = grown;
            self.dirty = true;
        }
    }

    /// The glyph for a code point at a size, rasterised on first use.
    fn glyph(&mut self, code: u32, size: f32) -> Option<Glyph> {
        self.glyph_in(0, code, size)
    }

    /// The glyph of a font for a code point at a pixel height, rasterised on
    /// first use; `None` when the font does not exist or the atlas is full. A
    /// code point the font lacks gives the font's missing glyph.
    pub fn glyph_in(&mut self, font: usize, code: u32, size: f32) -> Option<Glyph> {
        if size <= 0.0 {
            return None;
        }
        let key = (font, code, (size * 4.0).round() as u32);
        if let Some(found) = self.glyphs.get(&key) {
            return Some(*found);
        }
        let face = self.faces.get(font)?;
        let scale = face.font.scale_for_pixel_height(size);
        let index = face.font.glyph_index(code);
        let (advance, _) = face.font.glyph_metrics(index);
        let bitmap = face.font.rasterize(index, scale);
        let mut made = Glyph {
            uv: Rect::default(),
            offset: Vec2::default(),
            size: Vec2::default(),
            advance: advance as f32 * scale,
        };
        if let Some(bitmap) = bitmap {
            made.offset = Vec2::new(bitmap.offset_x as f32, bitmap.offset_y as f32);
            made.size = Vec2::new(bitmap.width as f32, bitmap.height as f32);
            if bitmap.width > 0 && bitmap.height > 0 {
                let (x, y) = self.reserve(bitmap.width, bitmap.height)?;
                for row in 0..bitmap.height {
                    for column in 0..bitmap.width {
                        let at = (((y + row) * self.extent + x + column) * 4) as usize;
                        let coverage = bitmap.pixels[(row * bitmap.width + column) as usize];
                        self.pixels[at] = 255;
                        self.pixels[at + 1] = 255;
                        self.pixels[at + 2] = 255;
                        self.pixels[at + 3] = coverage;
                    }
                }
                self.dirty = true;
                let extent = self.extent as f32;
                made.uv = Rect::new(
                    Vec2::new(x as f32 / extent, y as f32 / extent),
                    Vec2::new(bitmap.width as f32 / extent, bitmap.height as f32 / extent),
                );
            }
        }
        self.glyphs.insert(key, made);
        Some(made)
    }

    /// The kerning between two code points of a font at a pixel height, in
    /// pixels.
    pub fn kerning_in(&self, font: usize, first: u32, second: u32, size: f32) -> f32 {
        let Some(face) = self.faces.get(font) else {
            return 0.0;
        };
        let scale = face.font.scale_for_pixel_height(size);
        let pair = face
            .font
            .kern_advance(face.font.glyph_index(first), face.font.glyph_index(second));
        pair as f32 * scale
    }

    /// The width of text, kerning included, and the line height at a size.
    pub fn measure(&mut self, text: &[u8], size: f32) -> Vec2 {
        let metrics = self.face(size);
        if self.faces.is_empty() {
            return Vec2::new(text.len() as f32 * size * 0.5, metrics.line_height);
        }
        let codes = decode_utf8(text);
        let mut width = 0.0_f32;
        for (index, code) in codes.iter().enumerate() {
            let Some(entry) = self.glyph(*code, size) else {
                continue;
            };
            width += entry.advance;
            if let Some(next) = codes.get(index + 1) {
                width += self.kerning_in(0, *code, *next, size);
            }
        }
        Vec2::new(width, metrics.line_height)
    }

    /// The region of the opaque block solid fills sample.
    pub fn white_pixel(&self) -> Rect {
        let extent = self.extent as f32;
        Rect::new(
            Vec2::new(1.0 / extent, 1.0 / extent),
            Vec2::new(1.0 / extent, 1.0 / extent),
        )
    }

    /// The width and height of the atlas.
    pub fn extent(&self) -> u32 {
        self.extent
    }

    /// The RGBA pixels.
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    /// Whether the pixels changed since the last call; clears the mark.
    pub fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }
}

impl Default for Atlas {
    /// An atlas with no font.
    fn default() -> Self {
        Self::new()
    }
}

/// The colour packed into eight bits a channel, red lowest.
fn packed(color: Color) -> u32 {
    let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u32;
    channel(color.r) | (channel(color.g) << 8) | (channel(color.b) << 16) | (channel(color.a) << 24)
}

/// What a quad is made of.
struct Quad {
    /// Where it goes.
    rect: Rect,
    /// The region of the texture.
    uv: Rect,
    /// The tint.
    color: Color,
    /// How the shader reads it.
    mode: u32,
    /// The corner radius.
    radius: f32,
    /// The outline width.
    stroke: f32,
}

/// The state of a recording.
struct Recording {
    /// The glyph atlas.
    atlas: Atlas,
    /// The vertices.
    vertices: Vec<Vertex>,
    /// The indices.
    indices: Vec<u32>,
    /// The commands.
    commands: Vec<Command>,
    /// The clips pushed.
    clips: Vec<Rect>,
    /// The rectangle everything is clipped to when no clip is pushed.
    viewport: Rect,
    /// The texture of the quad being added.
    texture: u64,
    /// The offsets saved by pushes.
    offsets: Vec<Vec2>,
    /// The offset in force.
    offset: Vec2,
}

impl Recording {
    /// The innermost clip, or the viewport.
    fn clip(&self) -> Rect {
        self.clips.last().copied().unwrap_or(self.viewport)
    }

    /// Makes sure the last command matches the clip and a texture.
    fn use_texture(&mut self, texture: u64) {
        let area = self.clip();
        let clip = [area.left(), area.top(), area.right(), area.bottom()];
        if let Some(last) = self.commands.last_mut() {
            let same_clip = last.clip == clip;
            if last.texture == texture && same_clip {
                return;
            }
            if last.index_count == 0 {
                last.texture = texture;
                last.clip = clip;
                return;
            }
        }
        self.commands.push(Command {
            first_index: self.indices.len() as u32,
            index_count: 0,
            clip,
            texture,
        });
    }

    /// Adds one axis-aligned quad, unless it is empty, transparent or clipped
    /// away.
    fn quad(&mut self, quad: &Quad) {
        if quad.rect.size.x <= 0.0 || quad.rect.size.y <= 0.0 || quad.color.a <= 0.0 {
            return;
        }
        let visible = self.clip().intersection(&quad.rect);
        if visible.size.x <= 0.0 || visible.size.y <= 0.0 {
            return;
        }
        self.use_texture(self.texture);

        let mut target = quad.rect;
        if quad.mode == mode::ROUNDED_FILL || quad.mode == mode::ROUNDED_STROKE {
            target = quad.rect.grow(SDF_BLEED);
        }
        let base = self.vertices.len() as u32;
        let tint = packed(quad.color);
        let centre = quad.rect.center();
        let half = quad.rect.size * 0.5;
        let corners = [
            target.position,
            Vec2::new(target.right(), target.top()),
            target.end(),
            Vec2::new(target.left(), target.bottom()),
        ];
        let uv = quad.uv;
        let texels = [
            uv.position,
            Vec2::new(uv.right(), uv.top()),
            uv.end(),
            Vec2::new(uv.left(), uv.bottom()),
        ];
        for index in 0..4 {
            self.vertices.push(Vertex {
                position: [corners[index].x, corners[index].y],
                uv: [texels[index].x, texels[index].y],
                rect_center: [centre.x, centre.y],
                rect_half: [half.x, half.y],
                color: tint,
                radii: [quad.radius; 4],
                stroke: quad.stroke,
                border_color: 0,
                mode: quad.mode,
            });
        }
        for offset in [0, 1, 2, 0, 2, 3] {
            self.indices.push(base + offset);
        }
        if let Some(last) = self.commands.last_mut() {
            last.index_count += 6;
        }
    }
}

/// A painter that records what it is asked to draw, with a glyph atlas for
/// text.
pub struct ListPainter {
    /// What has been recorded.
    state: Mutex<Recording>,
}

impl ListPainter {
    /// A painter with an empty recording and no font.
    pub fn new() -> Self {
        Self {
            state: Mutex::new(Recording {
                atlas: Atlas::new(),
                vertices: Vec::new(),
                indices: Vec::new(),
                commands: Vec::new(),
                clips: Vec::new(),
                viewport: Rect::default(),
                texture: 0,
                offsets: Vec::new(),
                offset: Vec2::default(),
            }),
        }
    }

    /// Runs `action` on the recording.
    fn with<R>(&self, action: impl FnOnce(&mut Recording) -> R) -> R {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        action(&mut state)
    }

    /// Loads the font text is drawn with; false when it cannot be used.
    pub fn load_font(&self, bytes: Vec<u8>) -> bool {
        self.with(|state| state.atlas.load(bytes))
    }

    /// Discards the last frame and starts recording against a viewport.
    pub fn begin(&self, viewport: Rect) {
        self.with(|state| {
            state.vertices.clear();
            state.indices.clear();
            state.commands.clear();
            state.clips.clear();
            state.offsets.clear();
            state.offset = Vec2::default();
            state.viewport = viewport;
            state.texture = 0;
        });
    }

    /// Runs `action` on the recorded vertices, indices and commands.
    pub fn with_data<R>(&self, action: impl FnOnce(&[Vertex], &[u32], &[Command]) -> R) -> R {
        self.with(|state| action(&state.vertices, &state.indices, &state.commands))
    }

    /// Runs `action` on the atlas pixels and size when they changed since the
    /// last call.
    pub fn with_dirty_atlas<R>(&self, action: impl FnOnce(u32, &[u8]) -> R) -> Option<R> {
        self.with(|state| {
            if state.atlas.take_dirty() {
                Some(action(state.atlas.extent(), state.atlas.pixels()))
            } else {
                None
            }
        })
    }
}

impl Default for ListPainter {
    /// A painter with an empty recording.
    fn default() -> Self {
        Self::new()
    }
}

impl Painter for ListPainter {
    /// Translates what follows by `delta`.
    fn push_offset(&self, delta: Vec2) {
        self.with(|state| {
            state.offsets.push(state.offset);
            state.offset = state.offset + delta;
        });
    }

    /// Restores the offset before the last push.
    fn pop_offset(&self) {
        self.with(|state| match state.offsets.pop() {
            Some(previous) => state.offset = previous,
            None => state.offset = Vec2::default(),
        });
    }

    /// The accumulated offset.
    fn offset(&self) -> Vec2 {
        self.with(|state| state.offset)
    }

    /// Intersects drawing with `rect`.
    fn push_clip(&self, rect: Rect) {
        self.with(|state| {
            let clip = state.clip().intersection(&rect);
            state.clips.push(clip);
        });
    }

    /// Removes the latest clip.
    fn pop_clip(&self) {
        self.with(|state| {
            state.clips.pop();
        });
    }

    /// Fills a rectangle.
    fn fill_rect(&self, rect: Rect, color: Color, corner_radius: f32) {
        self.with(|state| {
            let target = Rect::new(state.offset + rect.position, rect.size);
            state.texture = 0;
            let uv = state.atlas.white_pixel();
            state.quad(&Quad {
                rect: target,
                uv,
                color,
                mode: if corner_radius <= 0.0 {
                    mode::TEXTURED
                } else {
                    mode::ROUNDED_FILL
                },
                radius: corner_radius,
                stroke: 0.0,
            });
        });
    }

    /// Outlines a rectangle.
    fn stroke_rect(&self, rect: Rect, color: Color, width: f32, corner_radius: f32) {
        self.with(|state| {
            let target = Rect::new(state.offset + rect.position, rect.size);
            state.texture = 0;
            let uv = state.atlas.white_pixel();
            state.quad(&Quad {
                rect: target,
                uv,
                color,
                mode: mode::ROUNDED_STROKE,
                radius: corner_radius,
                stroke: select_max(width, 1.0),
            });
        });
    }

    /// Draws a texture region.
    fn fill_texture_rect(&self, rect: Rect, texture: u64, uv: Rect, modulate: Color) {
        if texture == 0 {
            return;
        }
        self.with(|state| {
            state.texture = texture;
            let target = Rect::new(state.offset + rect.position, rect.size);
            state.quad(&Quad {
                rect: target,
                uv,
                color: modulate,
                mode: mode::TEXTURED,
                radius: 0.0,
                stroke: 0.0,
            });
            state.texture = 0;
        });
    }

    /// Draws a line.
    fn draw_line(&self, from: Vec2, to: Vec2, color: Color, width: f32) {
        self.with(|state| {
            let from = state.offset + from;
            let to = state.offset + to;
            let along = to - from;
            let span = (along.x * along.x + along.y * along.y).sqrt();
            if span <= 0.0001 {
                return;
            }
            let half = select_max(width, 1.0) * 0.5;
            let normal = Vec2::new(-along.y / span * half, along.x / span * half);

            state.texture = 0;
            state.use_texture(0);
            let base = state.vertices.len() as u32;
            let tint = packed(color);
            let white = state.atlas.white_pixel();
            let corners = [from - normal, to - normal, to + normal, from + normal];
            for corner in corners {
                state.vertices.push(Vertex {
                    position: [corner.x, corner.y],
                    uv: [white.position.x, white.position.y],
                    color: tint,
                    mode: mode::TEXTURED,
                    ..Vertex::default()
                });
            }
            for index in [0, 1, 2, 0, 2, 3] {
                state.indices.push(base + index);
            }
            if let Some(last) = state.commands.last_mut() {
                last.index_count += 6;
            }
        });
    }

    /// Draws text, every glyph on whole pixels so that none is blurred.
    fn draw_text(&self, position: Vec2, text: &[u8], font_size: f32, color: Color) {
        if text.is_empty() || color.a <= 0.0 {
            return;
        }
        self.with(|state| {
            let metrics = state.atlas.face(font_size);
            let codes = decode_utf8(text);
            let mut pen = state.offset + position;
            pen.y = (pen.y + metrics.ascent).round();
            state.texture = 0;
            for code in codes {
                let Some(entry) = state.atlas.glyph(code, font_size) else {
                    continue;
                };
                if entry.size.x > 0.0 && entry.size.y > 0.0 {
                    state.quad(&Quad {
                        rect: Rect::new(
                            Vec2::new((pen.x + entry.offset.x).round(), pen.y + entry.offset.y),
                            entry.size,
                        ),
                        uv: entry.uv,
                        color,
                        mode: mode::GLYPH,
                        radius: 0.0,
                        stroke: 0.0,
                    });
                }
                pen.x += entry.advance;
            }
        });
    }

    /// The size of a line of text.
    fn measure_text(&self, text: &[u8], font_size: f32) -> Vec2 {
        self.with(|state| state.atlas.measure(text, font_size))
    }

    /// The font measurements at a size.
    fn metrics(&self, font_size: f32) -> FontMetrics {
        self.with(|state| state.atlas.face(font_size))
    }
}

/// The paths of fonts common to the supported desktops, best first.
const SYSTEM_FONTS: [&str; 8] = [
    "/usr/share/fonts/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/liberation/LiberationSans-Regular.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
    "C:/Windows/Fonts/segoeui.ttf",
    "C:/Windows/Fonts/arial.ttf",
    "/System/Library/Fonts/SFNS.ttf",
];

/// The bytes of the first system font that exists.
pub fn find_system_font() -> Option<Vec<u8>> {
    SYSTEM_FONTS
        .iter()
        .find_map(|path| std::fs::read(path).ok())
}
