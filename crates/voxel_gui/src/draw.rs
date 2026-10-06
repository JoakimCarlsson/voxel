//! The draw list: primitives in logical pixels written as `voxel_ui` draw-list
//! vertices, indices and commands that `voxel_render::UiPass` replays.
//!
//! Submission order is the paint order: what is recorded later covers what was
//! recorded earlier, glyphs and shapes interleaved. A layer opened with
//! [`DrawList::push_layer`] records into buffers of its own that are
//! concatenated after everything of the layers below at [`DrawList::finish`],
//! which is how popups, tooltips and drag ghosts end up over the whole tree
//! whatever order they were recorded in. Every coordinate is multiplied by the
//! display scale factor when it is written.

use voxel_ui::drawlist::{Command, Vertex, mode};

use crate::color::{Fill, Rgba};
use crate::geometry::{Corners, Point, Rect, Size};
use crate::text::{ShapedRun, TextSystem};

/// How far a rounded quad extends past its rectangle for the edge, in physical
/// pixels; the renderer's own bleed.
const SDF_BLEED: f32 = 1.5;
/// The most a mitered corner of a line may extend, as a multiple of its half width.
const MITER_LIMIT: f32 = 4.0;

/// The vertices, indices and commands of a frame, ready for the interface pass.
///
/// The vertex layout is that of `voxel_render::UiVertex`, so a slice of
/// vertices casts to the renderer's with `bytemuck::cast_slice`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DrawOutput {
    /// The vertices every index refers to.
    pub vertices: Vec<Vertex>,
    /// Triangle list indices.
    pub indices: Vec<u32>,
    /// Runs of indices under one clip and texture, in draw order.
    pub commands: Vec<Command>,
}

impl DrawOutput {
    /// Empties the output, keeping its allocations.
    pub fn clear(&mut self) {
        self.vertices.clear();
        self.indices.clear();
        self.commands.clear();
    }

    /// Whether nothing would be drawn.
    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    /// The vertices as bytes, in the layout of `voxel_render::UiVertex`: cast
    /// them with `bytemuck::cast_slice::<u8, UiVertex>` for the interface pass.
    pub fn vertex_bytes(&self) -> &[u8] {
        bytemuck::cast_slice(&self.vertices)
    }

    /// The number of triangles.
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    /// Appends another output after this one, rebasing its indices.
    fn append(&mut self, other: &Self) {
        let vertex_base = self.vertices.len() as u32;
        let index_base = self.indices.len() as u32;
        self.vertices.extend_from_slice(&other.vertices);
        self.indices
            .extend(other.indices.iter().map(|index| index + vertex_base));
        self.commands
            .extend(other.commands.iter().map(|command| Command {
                first_index: command.first_index + index_base,
                ..*command
            }));
    }

    /// Makes sure the last command draws under a clip and texture, starting a
    /// new one when it does not.
    fn use_command(&mut self, clip: [f32; 4], texture: u64) {
        if let Some(last) = self.commands.last_mut() {
            if last.clip == clip && last.texture == texture {
                return;
            }
            if last.index_count == 0 {
                last.clip = clip;
                last.texture = texture;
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

    /// Adds triangle indices relative to a vertex base to the current command.
    fn add_indices(&mut self, base: u32, relative: &[u32]) {
        self.indices
            .extend(relative.iter().map(|index| base + index));
        if let Some(last) = self.commands.last_mut() {
            last.index_count += relative.len() as u32;
        }
    }
}

/// Recorded geometry of another painter, to be added to a [`DrawList`].
#[derive(Clone, Copy, Debug)]
pub struct Foreign<'a> {
    /// The vertices every index refers to.
    pub vertices: &'a [Vertex],
    /// Triangle list indices.
    pub indices: &'a [u32],
    /// Runs of indices under one clip, in draw order.
    pub commands: &'a [Command],
    /// The texture the runs without one of their own sample, zero for the atlas
    /// of the draw list.
    pub texture: u64,
    /// Where the origin of the recording lies, in logical pixels.
    pub origin: Point,
    /// How many logical pixels one unit of the recording covers.
    pub zoom: f32,
}

/// A packed colour decoded from sRGB to linear light.
fn decode_packed(packed: u32) -> u32 {
    let channel = |shift: u32| ((packed >> shift) & 0xFF) as f32 / 255.0;
    Rgba::new(channel(0), channel(8), channel(16), channel(24))
        .to_linear()
        .pack()
}

/// How a rectangle is painted: its fill, its corners and its border.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RectStyle {
    /// The fill inside the border.
    pub fill: Fill,
    /// The corner radii.
    pub radii: Corners,
    /// The border width, drawn inside the rectangle.
    pub border_width: f32,
    /// The border colour.
    pub border_color: Rgba,
}

impl RectStyle {
    /// A filled rectangle with square corners and no border.
    pub fn filled(fill: impl Into<Fill>) -> Self {
        Self {
            fill: fill.into(),
            radii: Corners::ZERO,
            border_width: 0.0,
            border_color: Rgba::TRANSPARENT,
        }
    }

    /// The style with rounded corners.
    pub fn rounded(self, radii: impl Into<Corners>) -> Self {
        Self {
            radii: radii.into(),
            ..self
        }
    }

    /// The style with a border.
    pub fn bordered(self, width: f32, color: Rgba) -> Self {
        Self {
            border_width: width,
            border_color: color,
            ..self
        }
    }

    /// Whether the style would draw nothing.
    pub fn is_invisible(&self) -> bool {
        let no_border = self.border_width <= 0.0 || self.border_color.is_transparent();
        self.fill.is_transparent() && no_border
    }
}

/// The primitives of one frame.
pub struct DrawList {
    /// The buffers of each layer; the first is the base layer.
    layers: Vec<DrawOutput>,
    /// The layers being recorded into, innermost last.
    active: Vec<usize>,
    /// The clip stack of the layer being recorded into, never empty.
    clips: Vec<Rect>,
    /// The clip stacks saved while a layer is open.
    saved_clips: Vec<Vec<Rect>>,
    /// The window in logical pixels.
    viewport: Size,
    /// The display scale factor.
    scale: f32,
    /// The texture coordinate of the white texel solid shapes sample.
    white: [f32; 2],
    /// Whether colours are decoded to linear light for an sRGB target.
    linear: bool,
    /// Whether the text of each visible run is kept for inspection.
    recording_text: bool,
    /// The text and line box of each visible run of the frame, when recording.
    text_runs: Vec<(String, Rect)>,
}

impl DrawList {
    /// An empty list for a window of `viewport` logical pixels.
    pub fn new(viewport: Size, scale: f32) -> Self {
        let mut list = Self {
            layers: Vec::new(),
            active: Vec::new(),
            clips: Vec::new(),
            saved_clips: Vec::new(),
            viewport,
            scale,
            white: [0.0, 0.0],
            linear: false,
            recording_text: false,
            text_runs: Vec::new(),
        };
        list.begin(viewport, scale, [0.0, 0.0]);
        list
    }

    /// Discards everything recorded and starts a frame.
    ///
    /// `white` is the texture coordinate of the atlas's white texel.
    pub fn begin(&mut self, viewport: Size, scale: f32, white: [f32; 2]) {
        self.layers.clear();
        self.layers.push(DrawOutput::default());
        self.active.clear();
        self.active.push(0);
        self.clips.clear();
        self.clips.push(Rect::new(Point::ZERO, viewport));
        self.saved_clips.clear();
        self.viewport = viewport;
        self.scale = if scale > 0.0 { scale } else { 1.0 };
        self.white = white;
        self.text_runs.clear();
    }

    /// Keeps the text and line box of every visible run drawn from now on, for
    /// tests and tools that look for what is on screen.
    pub fn record_text(&mut self, recording: bool) {
        self.recording_text = recording;
    }

    /// The text and line box of each visible run of the frame, in paint order.
    pub fn text_runs(&self) -> &[(String, Rect)] {
        &self.text_runs
    }

    /// Decodes colours to linear light when set, for a target that encodes sRGB
    /// on write, so colours appear as authored.
    pub fn set_linear_output(&mut self, linear: bool) {
        self.linear = linear;
    }

    /// The window in logical pixels.
    pub fn viewport(&self) -> Rect {
        Rect::new(Point::ZERO, self.viewport)
    }

    /// The display scale factor.
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// The clip primitives are confined to.
    pub fn clip(&self) -> Rect {
        self.clips.last().copied().unwrap_or_default()
    }

    /// Confines later primitives to `rect` as well as the current clip.
    pub fn push_clip(&mut self, rect: Rect) {
        let clip = self.clip().intersect(rect);
        self.clips.push(clip);
    }

    /// Restores the clip before the matching [`DrawList::push_clip`].
    pub fn pop_clip(&mut self) {
        if self.clips.len() > 1 {
            self.clips.pop();
        }
    }

    /// Opens a layer drawn over everything of the layers below; its clip starts
    /// as the whole window. Returns the layer number.
    pub fn push_layer(&mut self) -> u32 {
        self.layers.push(DrawOutput::default());
        self.active.push(self.layers.len() - 1);
        let outer = std::mem::replace(&mut self.clips, vec![Rect::new(Point::ZERO, self.viewport)]);
        self.saved_clips.push(outer);
        (self.layers.len() - 1) as u32
    }

    /// Returns to the layer before the matching [`DrawList::push_layer`].
    pub fn pop_layer(&mut self) {
        if self.active.len() > 1 {
            self.active.pop();
            if let Some(outer) = self.saved_clips.pop() {
                self.clips = outer;
            }
        }
    }

    /// The number of the layer being recorded into; zero is the base layer.
    pub fn layer(&self) -> u32 {
        self.active.last().copied().unwrap_or(0) as u32
    }

    /// Concatenates the layers, lowest first, into the frame's output.
    pub fn finish(&mut self) -> DrawOutput {
        let mut output = DrawOutput::default();
        for layer in &self.layers {
            output.append(layer);
        }
        output
    }

    /// The buffers being recorded into.
    fn buffer(&mut self) -> &mut DrawOutput {
        let index = self.active.last().copied().unwrap_or(0);
        &mut self.layers[index]
    }

    /// The current clip in physical pixels as left, top, right, bottom.
    fn physical_clip(&self) -> [f32; 4] {
        let clip = self.clip();
        let scale = self.scale;
        [
            (clip.left() * scale).round(),
            (clip.top() * scale).round(),
            (clip.right() * scale).round(),
            (clip.bottom() * scale).round(),
        ]
    }

    /// A colour packed for a vertex.
    fn pack(&self, color: Rgba) -> u32 {
        if self.linear {
            color.to_linear().pack()
        } else {
            color.pack()
        }
    }

    /// Whether anything inside `bounds` could be seen through the clip.
    fn visible(&self, bounds: Rect) -> bool {
        !bounds.is_empty() && bounds.overlaps(&self.clip())
    }

    /// Adds a rectangle with a fill, corners and a border.
    pub fn rect(&mut self, bounds: Rect, style: &RectStyle) {
        if style.is_invisible() || !self.visible(bounds) {
            return;
        }
        let scale = self.scale;
        let physical = Rect::from_xywh(
            bounds.left() * scale,
            bounds.top() * scale,
            bounds.width() * scale,
            bounds.height() * scale,
        );
        let radii = style.radii.to_array().map(|radius| radius * scale);
        let rounded = radii.iter().any(|radius| *radius > 0.0) || style.border_width > 0.0;
        let colors = style.fill.corner_colors().map(|color| self.pack(color));
        let border = self.pack(style.border_color);
        let white = self.white;
        let clip = self.physical_clip();
        let (target, shape_mode) = if rounded {
            (physical.outset(SDF_BLEED), mode::ROUNDED_FILL)
        } else {
            (physical, mode::TEXTURED)
        };
        let centre = physical.center();
        let corners = [
            Point::new(target.left(), target.top()),
            Point::new(target.right(), target.top()),
            Point::new(target.right(), target.bottom()),
            Point::new(target.left(), target.bottom()),
        ];
        let stroke = if style.border_width > 0.0 {
            (style.border_width * scale).max(1.0)
        } else {
            0.0
        };
        let buffer = self.buffer();
        buffer.use_command(clip, 0);
        let base = buffer.vertices.len() as u32;
        for index in 0..4 {
            buffer.vertices.push(Vertex {
                position: [corners[index].x, corners[index].y],
                uv: white,
                rect_center: [centre.x, centre.y],
                rect_half: [physical.width() * 0.5, physical.height() * 0.5],
                color: colors[index],
                radii,
                stroke,
                border_color: border,
                mode: shape_mode,
            });
        }
        buffer.add_indices(base, &[0, 1, 2, 0, 2, 3]);
    }

    /// Adds a square-cornered rectangle with a fill.
    pub fn fill_rect(&mut self, bounds: Rect, fill: impl Into<Fill>) {
        self.rect(bounds, &RectStyle::filled(fill));
    }

    /// Adds the outline of a rectangle inside its bounds.
    pub fn stroke_rect(
        &mut self,
        bounds: Rect,
        color: Rgba,
        width: f32,
        radii: impl Into<Corners>,
    ) {
        self.rect(
            bounds,
            &RectStyle::filled(Rgba::TRANSPARENT)
                .rounded(radii)
                .bordered(width, color),
        );
    }

    /// Adds a filled circle.
    pub fn circle(&mut self, center: Point, radius: f32, fill: impl Into<Fill>) {
        let bounds = Rect::from_xywh(
            center.x - radius,
            center.y - radius,
            radius * 2.0,
            radius * 2.0,
        );
        self.rect(bounds, &RectStyle::filled(fill).rounded(radius));
    }

    /// Adds the outline of a circle, drawn inside its radius.
    pub fn circle_outline(&mut self, center: Point, radius: f32, color: Rgba, width: f32) {
        let bounds = Rect::from_xywh(
            center.x - radius,
            center.y - radius,
            radius * 2.0,
            radius * 2.0,
        );
        self.stroke_rect(bounds, color, width, radius);
    }

    /// Adds an antialiased line segment.
    pub fn line(&mut self, from: Point, to: Point, color: Rgba, width: f32) {
        self.polyline(&[from, to], color, width, false);
    }

    /// Adds an antialiased polyline with mitered joins; closed when `closed`.
    pub fn polyline(&mut self, points: &[Point], color: Rgba, width: f32, closed: bool) {
        if points.len() < 2 || color.is_transparent() || width <= 0.0 {
            return;
        }
        let bounds = points.iter().fold(Rect::ZERO, |bounds, point| {
            bounds.union(Rect::from_xywh(point.x, point.y, 0.0, 0.0).outset(width + 1.0))
        });
        if !self.visible(bounds) {
            return;
        }
        let scale = self.scale;
        let physical: Vec<Point> = points
            .iter()
            .map(|point| Point::new(point.x * scale, point.y * scale))
            .collect();
        let physical_width = width * scale;
        let alpha = physical_width.min(1.0);
        let half = physical_width.max(1.0) * 0.5;
        let inner = (half - 0.5).max(0.0);
        let outer = half + 0.5;
        let normals = miter_normals(&physical, closed);
        let solid = self.pack(color.alpha(alpha));
        let fringe = self.pack(color.with_alpha(0.0));
        let white = self.white;
        let clip = self.physical_clip();
        let buffer = self.buffer();
        buffer.use_command(clip, 0);
        let base = buffer.vertices.len() as u32;
        for (point, normal) in physical.iter().zip(&normals) {
            let offsets = [
                (-outer, fringe),
                (-inner, solid),
                (inner, solid),
                (outer, fringe),
            ];
            for (offset, tint) in offsets {
                buffer.vertices.push(Vertex {
                    position: [point.x + normal.x * offset, point.y + normal.y * offset],
                    uv: white,
                    color: tint,
                    mode: mode::TEXTURED,
                    ..Vertex::default()
                });
            }
        }
        let count = physical.len() as u32;
        let segments = if closed { count } else { count - 1 };
        let mut relative = Vec::with_capacity(segments as usize * 18);
        for segment in 0..segments {
            let a = segment * 4;
            let b = ((segment + 1) % count) * 4;
            for strip in 0..3 {
                relative.extend_from_slice(&[a + strip, a + strip + 1, b + strip + 1]);
                relative.extend_from_slice(&[a + strip, b + strip + 1, b + strip]);
            }
        }
        buffer.add_indices(base, &relative);
    }

    /// Adds an antialiased filled triangle.
    pub fn triangle(&mut self, a: Point, b: Point, c: Point, color: Rgba) {
        self.convex_polygon(&[a, b, c], color);
    }

    /// Adds an antialiased filled convex polygon.
    pub fn convex_polygon(&mut self, points: &[Point], color: Rgba) {
        if points.len() < 3 || color.is_transparent() {
            return;
        }
        let bounds = points.iter().fold(Rect::ZERO, |bounds, point| {
            bounds.union(Rect::from_xywh(point.x, point.y, 0.0, 0.0).outset(1.0))
        });
        if !self.visible(bounds) {
            return;
        }
        let scale = self.scale;
        let mut physical: Vec<Point> = points
            .iter()
            .map(|point| Point::new(point.x * scale, point.y * scale))
            .collect();
        if signed_area(&physical) < 0.0 {
            physical.reverse();
        }
        let normals = miter_normals(&physical, true);
        let solid = self.pack(color);
        let fringe = self.pack(color.with_alpha(0.0));
        let white = self.white;
        let clip = self.physical_clip();
        let buffer = self.buffer();
        buffer.use_command(clip, 0);
        let base = buffer.vertices.len() as u32;
        for (point, normal) in physical.iter().zip(&normals) {
            for (offset, tint) in [(0.5, solid), (-0.5, fringe)] {
                buffer.vertices.push(Vertex {
                    position: [point.x + normal.x * offset, point.y + normal.y * offset],
                    uv: white,
                    color: tint,
                    mode: mode::TEXTURED,
                    ..Vertex::default()
                });
            }
        }
        let count = physical.len() as u32;
        let mut relative = Vec::new();
        for index in 2..count {
            relative.extend_from_slice(&[0, (index - 1) * 2, index * 2]);
        }
        for index in 0..count {
            let next = (index + 1) % count;
            relative.extend_from_slice(&[index * 2, next * 2, next * 2 + 1]);
            relative.extend_from_slice(&[index * 2, next * 2 + 1, index * 2 + 1]);
        }
        buffer.add_indices(base, &relative);
    }

    /// Adds a texture region stretched over a rectangle and tinted.
    ///
    /// `uv` is in normalised texture coordinates; texture zero is the atlas.
    pub fn texture(&mut self, bounds: Rect, texture: u64, uv: Rect, tint: Rgba) {
        if tint.is_transparent() || !self.visible(bounds) {
            return;
        }
        let scale = self.scale;
        let color = self.pack(tint);
        let clip = self.physical_clip();
        let left = bounds.left() * scale;
        let top = bounds.top() * scale;
        let right = bounds.right() * scale;
        let bottom = bounds.bottom() * scale;
        let corners = [(left, top), (right, top), (right, bottom), (left, bottom)];
        let texels = [
            (uv.left(), uv.top()),
            (uv.right(), uv.top()),
            (uv.right(), uv.bottom()),
            (uv.left(), uv.bottom()),
        ];
        let buffer = self.buffer();
        buffer.use_command(clip, texture);
        let base = buffer.vertices.len() as u32;
        for index in 0..4 {
            buffer.vertices.push(Vertex {
                position: [corners[index].0, corners[index].1],
                uv: [texels[index].0, texels[index].1],
                color,
                mode: mode::TEXTURED,
                ..Vertex::default()
            });
        }
        buffer.add_indices(base, &[0, 1, 2, 0, 2, 3]);
    }

    /// Adds the recorded geometry of another painter, for example a game
    /// interface drawn by `voxel_ui`, in the order it is submitted here.
    ///
    /// Positions are in the units of the recording, scaled by `foreign.zoom`
    /// and placed at `foreign.origin`; clips are
    /// intersected with the clip in force. Glyph and image samples read
    /// `foreign.texture`.
    pub fn foreign(&mut self, foreign: &Foreign<'_>) {
        let display = self.scale;
        let scale = display * foreign.zoom;
        let linear = self.linear;
        let outer = self.physical_clip();
        let shift = [foreign.origin.x * display, foreign.origin.y * display];
        let buffer = self.buffer();
        let vertex_base = buffer.vertices.len() as u32;
        for vertex in foreign.vertices {
            let mut moved = *vertex;
            moved.position = [
                (vertex.position[0] * scale) + shift[0],
                (vertex.position[1] * scale) + shift[1],
            ];
            moved.rect_center = [
                (vertex.rect_center[0] * scale) + shift[0],
                (vertex.rect_center[1] * scale) + shift[1],
            ];
            moved.rect_half = [vertex.rect_half[0] * scale, vertex.rect_half[1] * scale];
            moved.radii = vertex.radii.map(|radius| radius * scale);
            moved.stroke = vertex.stroke * scale;
            if linear {
                moved.color = decode_packed(vertex.color);
                moved.border_color = decode_packed(vertex.border_color);
            }
            buffer.vertices.push(moved);
        }
        for command in foreign.commands {
            let clip = [
                ((command.clip[0] * scale) + shift[0]).round().max(outer[0]),
                ((command.clip[1] * scale) + shift[1]).round().max(outer[1]),
                ((command.clip[2] * scale) + shift[0]).round().min(outer[2]),
                ((command.clip[3] * scale) + shift[1]).round().min(outer[3]),
            ];
            if clip[2] <= clip[0] || clip[3] <= clip[1] || command.index_count == 0 {
                continue;
            }
            let texture = if command.texture == 0 {
                foreign.texture
            } else {
                command.texture
            };
            buffer.use_command(clip, texture);
            let first = command.first_index as usize;
            let last = first + command.index_count as usize;
            if let Some(indices) = foreign.indices.get(first..last) {
                buffer.add_indices(vertex_base, indices);
            }
        }
    }

    /// Adds a shaped run with the top left of its line box at `origin`.
    ///
    /// Glyph positions are snapped to whole physical pixels.
    pub fn text(&mut self, system: &mut TextSystem, origin: Point, run: &ShapedRun, color: Rgba) {
        if color.is_transparent() || run.glyphs.is_empty() {
            return;
        }
        let ink = Rect::new(origin, run.size()).outset(run.height);
        if !self.visible(ink) {
            return;
        }
        if self.recording_text {
            let content = run.glyphs.iter().map(|glyph| glyph.character).collect();
            self.text_runs
                .push((content, Rect::new(origin, run.size())));
        }
        let scale = self.scale;
        let tint = self.pack(color);
        let clip = self.physical_clip();
        let baseline = ((origin.y + run.baseline) * scale).round();
        let style = run.style;
        let pending: Vec<(char, f32)> = run
            .glyphs
            .iter()
            .map(|glyph| (glyph.character, (origin.x + glyph.x) * scale))
            .collect();
        for (character, pen) in pending {
            if character.is_whitespace() {
                continue;
            }
            let Some(glyph) = system.glyph(character, style) else {
                continue;
            };
            if glyph.size.x <= 0.0 || glyph.size.y <= 0.0 {
                continue;
            }
            let x = (pen + glyph.offset.x).round();
            let y = baseline + glyph.offset.y;
            let (width, height) = (glyph.size.x, glyph.size.y);
            let corners = [
                (x, y),
                (x + width, y),
                (x + width, y + height),
                (x, y + height),
            ];
            let texels = [
                (glyph.uv.left(), glyph.uv.top()),
                (glyph.uv.right(), glyph.uv.top()),
                (glyph.uv.right(), glyph.uv.bottom()),
                (glyph.uv.left(), glyph.uv.bottom()),
            ];
            let buffer = self.buffer();
            buffer.use_command(clip, 0);
            let base = buffer.vertices.len() as u32;
            for index in 0..4 {
                buffer.vertices.push(Vertex {
                    position: [corners[index].0, corners[index].1],
                    uv: [texels[index].0, texels[index].1],
                    rect_center: [x + width * 0.5, y + height * 0.5],
                    rect_half: [width * 0.5, height * 0.5],
                    color: tint,
                    mode: mode::GLYPH,
                    ..Vertex::default()
                });
            }
            buffer.add_indices(base, &[0, 1, 2, 0, 2, 3]);
        }
    }
}

/// The signed area of a polygon, positive when it winds clockwise on screen.
fn signed_area(points: &[Point]) -> f32 {
    let mut area = 0.0;
    for index in 0..points.len() {
        let a = points[index];
        let b = points[(index + 1) % points.len()];
        area += a.x * b.y - b.x * a.y;
    }
    area * 0.5
}

/// The unit normal of the segment from `a` to `b`, to the right of its direction
/// on screen, or zero for a degenerate segment.
fn segment_normal(a: Point, b: Point) -> Point {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let length = (dx * dx + dy * dy).sqrt();
    if length <= f32::EPSILON {
        return Point::ZERO;
    }
    Point::new(-dy / length, dx / length)
}

/// The mitered normal at each point of a polyline, scaled so that offsetting by
/// a distance along it offsets both adjoining segments by that distance.
fn miter_normals(points: &[Point], closed: bool) -> Vec<Point> {
    let count = points.len();
    let mut normals = Vec::with_capacity(count);
    for index in 0..count {
        let before = if index > 0 {
            Some(segment_normal(points[index - 1], points[index]))
        } else if closed {
            Some(segment_normal(points[count - 1], points[index]))
        } else {
            None
        };
        let after = if index + 1 < count {
            Some(segment_normal(points[index], points[index + 1]))
        } else if closed {
            Some(segment_normal(points[index], points[0]))
        } else {
            None
        };
        let normal = match (before, after) {
            (Some(a), Some(b)) => {
                let sum = Point::new(a.x + b.x, a.y + b.y);
                let length = (sum.x * sum.x + sum.y * sum.y).sqrt();
                if length <= f32::EPSILON {
                    a
                } else {
                    let unit = Point::new(sum.x / length, sum.y / length);
                    let facing = (unit.x * a.x + unit.y * a.y).max(1.0 / MITER_LIMIT);
                    Point::new(unit.x / facing, unit.y / facing)
                }
            }
            (Some(only), None) | (None, Some(only)) => only,
            (None, None) => Point::ZERO,
        };
        normals.push(normal);
    }
    normals
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A list recording at scale one over a 200 by 100 window.
    fn list() -> DrawList {
        DrawList::new(Size::new(200.0, 100.0), 1.0)
    }

    /// A plain filled rectangle is one square-cornered textured quad.
    #[test]
    fn plain_rect_is_one_quad() {
        let mut list = list();
        list.fill_rect(Rect::from_xywh(10.0, 20.0, 30.0, 40.0), Rgba::WHITE);
        let output = list.finish();
        assert_eq!(output.vertices.len(), 4);
        assert_eq!(output.indices, vec![0, 1, 2, 0, 2, 3]);
        assert_eq!(output.vertices[0].position, [10.0, 20.0]);
        assert_eq!(output.vertices[2].position, [40.0, 60.0]);
        assert_eq!(output.vertices[0].mode, mode::TEXTURED);
        assert_eq!(output.commands.len(), 1);
        assert_eq!(output.commands[0].index_count, 6);
        assert_eq!(output.commands[0].clip, [0.0, 0.0, 200.0, 100.0]);
    }

    /// A border and per-corner radii become one rounded quad.
    #[test]
    fn border_and_radii_share_one_quad() {
        let mut list = list();
        let style = RectStyle::filled(Rgba::hex(0x222222))
            .rounded(Corners::new(1.0, 2.0, 3.0, 4.0))
            .bordered(1.0, Rgba::hex(0xFF0000));
        list.rect(Rect::from_xywh(0.0, 0.0, 50.0, 20.0), &style);
        let output = list.finish();
        assert_eq!(output.vertices.len(), 4);
        let vertex = output.vertices[0];
        assert_eq!(vertex.mode, mode::ROUNDED_FILL);
        assert_eq!(vertex.radii, [1.0, 2.0, 3.0, 4.0]);
        assert_eq!(vertex.stroke, 1.0);
        assert_eq!(vertex.border_color, Rgba::hex(0xFF0000).pack());
        assert_eq!(vertex.rect_half, [25.0, 10.0]);
        assert_eq!(vertex.rect_center, [25.0, 10.0]);
        assert!(vertex.position[0] < 0.0);
    }

    /// Rectangles that draw nothing add nothing.
    #[test]
    fn invisible_rects_are_skipped() {
        let mut list = list();
        list.fill_rect(Rect::from_xywh(0.0, 0.0, 10.0, 10.0), Rgba::TRANSPARENT);
        list.fill_rect(Rect::from_xywh(0.0, 0.0, 0.0, 10.0), Rgba::WHITE);
        list.fill_rect(Rect::from_xywh(500.0, 500.0, 10.0, 10.0), Rgba::WHITE);
        assert!(list.finish().is_empty());
    }

    /// A gradient colours each corner by its row.
    #[test]
    fn gradient_colors_corners() {
        let mut list = list();
        let top = Rgba::hex(0xFF0000);
        let bottom = Rgba::hex(0x0000FF);
        list.fill_rect(
            Rect::from_xywh(0.0, 0.0, 10.0, 10.0),
            Fill::Vertical(top, bottom),
        );
        let output = list.finish();
        assert_eq!(output.vertices[0].color, top.pack());
        assert_eq!(output.vertices[1].color, top.pack());
        assert_eq!(output.vertices[2].color, bottom.pack());
        assert_eq!(output.vertices[3].color, bottom.pack());
    }

    /// The scale factor multiplies positions and clips.
    #[test]
    fn scale_applies_at_the_edge() {
        let mut list = DrawList::new(Size::new(100.0, 50.0), 2.0);
        list.fill_rect(Rect::from_xywh(5.0, 5.0, 10.0, 10.0), Rgba::WHITE);
        let output = list.finish();
        assert_eq!(output.vertices[0].position, [10.0, 10.0]);
        assert_eq!(output.vertices[2].position, [30.0, 30.0]);
        assert_eq!(output.commands[0].clip, [0.0, 0.0, 200.0, 100.0]);
    }

    /// Clips split commands and nest by intersection.
    #[test]
    fn clips_split_commands() {
        let mut list = list();
        list.fill_rect(Rect::from_xywh(0.0, 0.0, 10.0, 10.0), Rgba::WHITE);
        list.push_clip(Rect::from_xywh(0.0, 0.0, 50.0, 50.0));
        list.push_clip(Rect::from_xywh(25.0, 25.0, 100.0, 100.0));
        assert_eq!(list.clip(), Rect::from_xywh(25.0, 25.0, 25.0, 25.0));
        list.fill_rect(Rect::from_xywh(30.0, 30.0, 10.0, 10.0), Rgba::WHITE);
        list.fill_rect(Rect::from_xywh(0.0, 0.0, 10.0, 10.0), Rgba::WHITE);
        list.pop_clip();
        list.pop_clip();
        list.fill_rect(Rect::from_xywh(60.0, 60.0, 10.0, 10.0), Rgba::WHITE);
        let output = list.finish();
        assert_eq!(output.commands.len(), 3);
        assert_eq!(output.commands[1].clip, [25.0, 25.0, 50.0, 50.0]);
        assert_eq!(output.commands[2].clip, [0.0, 0.0, 200.0, 100.0]);
        assert_eq!(output.commands[1].index_count, 6);
    }

    /// Layers are concatenated after the base layer in the order they were
    /// opened, whatever order they were recorded in, and indices stay valid.
    #[test]
    fn layers_concatenate_at_the_end() {
        let mut list = list();
        list.fill_rect(Rect::from_xywh(0.0, 0.0, 10.0, 10.0), Rgba::hex(0x111111));
        assert_eq!(list.push_layer(), 1);
        list.fill_rect(Rect::from_xywh(1.0, 1.0, 10.0, 10.0), Rgba::hex(0x222222));
        assert_eq!(list.layer(), 1);
        list.pop_layer();
        list.fill_rect(Rect::from_xywh(2.0, 2.0, 10.0, 10.0), Rgba::hex(0x333333));
        list.push_layer();
        list.fill_rect(Rect::from_xywh(3.0, 3.0, 10.0, 10.0), Rgba::hex(0x444444));
        list.pop_layer();
        let output = list.finish();
        let order: Vec<u32> = output
            .vertices
            .chunks(4)
            .map(|quad| quad[0].color)
            .collect();
        let expected: Vec<u32> = [0x111111, 0x333333, 0x222222, 0x444444]
            .iter()
            .map(|hex| Rgba::hex(*hex).pack())
            .collect();
        assert_eq!(order, expected);
        assert_eq!(output.indices.len(), 24);
        assert_eq!(*output.indices.iter().max().unwrap_or(&0), 15);
        let drawn: u32 = output
            .commands
            .iter()
            .map(|command| command.index_count)
            .sum();
        assert_eq!(drawn, 24);
        assert_eq!(output.commands[0].first_index, 0);
    }

    /// A layer starts with the whole window as its clip and restores the
    /// clip of the layer below when closed.
    #[test]
    fn layer_clip_is_independent() {
        let mut list = list();
        list.push_clip(Rect::from_xywh(0.0, 0.0, 10.0, 10.0));
        list.push_layer();
        assert_eq!(list.clip(), Rect::from_xywh(0.0, 0.0, 200.0, 100.0));
        list.pop_layer();
        assert_eq!(list.clip(), Rect::from_xywh(0.0, 0.0, 10.0, 10.0));
    }

    /// Texture quads carry their texture id and uv, and break batches.
    #[test]
    fn texture_quads_use_their_texture() {
        let mut list = list();
        list.fill_rect(Rect::from_xywh(0.0, 0.0, 10.0, 10.0), Rgba::WHITE);
        let uv = Rect::from_xywh(0.25, 0.25, 0.5, 0.5);
        list.texture(Rect::from_xywh(0.0, 0.0, 20.0, 20.0), 7, uv, Rgba::WHITE);
        let output = list.finish();
        assert_eq!(output.commands.len(), 2);
        assert_eq!(output.commands[1].texture, 7);
        assert_eq!(output.vertices[4].uv, [0.25, 0.25]);
        assert_eq!(output.vertices[6].uv, [0.75, 0.75]);
    }

    /// A line has a solid core flanked by transparent fringes.
    #[test]
    fn line_has_antialiased_fringe() {
        let mut list = list();
        list.line(
            Point::new(10.0, 10.0),
            Point::new(60.0, 10.0),
            Rgba::WHITE,
            2.0,
        );
        let output = list.finish();
        assert_eq!(output.vertices.len(), 8);
        assert_eq!(output.indices.len(), 18);
        let first: Vec<u32> = output.vertices[..4]
            .iter()
            .map(|vertex| vertex.color >> 24)
            .collect();
        assert_eq!(first, vec![0, 255, 255, 0]);
        let ys: Vec<f32> = output.vertices[..4]
            .iter()
            .map(|vertex| vertex.position[1])
            .collect();
        assert!(ys[0] < ys[1] && ys[1] < ys[2] && ys[2] < ys[3]);
        assert!((ys[3] - ys[0] - 3.0).abs() < 1e-4);
    }

    /// A closed polyline joins its last point to its first.
    #[test]
    fn closed_polyline_has_a_segment_per_point() {
        let mut list = list();
        let square = [
            Point::new(10.0, 10.0),
            Point::new(50.0, 10.0),
            Point::new(50.0, 50.0),
            Point::new(10.0, 50.0),
        ];
        list.polyline(&square, Rgba::WHITE, 1.0, true);
        let output = list.finish();
        assert_eq!(output.vertices.len(), 16);
        assert_eq!(output.indices.len(), 4 * 18);
        assert!(
            output
                .indices
                .iter()
                .all(|index| (*index as usize) < output.vertices.len())
        );
    }

    /// A triangle has a solid core and a transparent fringe, whichever way it
    /// winds.
    #[test]
    fn triangle_fringe() {
        for flip in [false, true] {
            let mut list = list();
            let mut points = [
                Point::new(10.0, 10.0),
                Point::new(50.0, 10.0),
                Point::new(30.0, 40.0),
            ];
            if flip {
                points.reverse();
            }
            list.triangle(points[0], points[1], points[2], Rgba::WHITE);
            let output = list.finish();
            assert_eq!(output.vertices.len(), 6);
            let inner_area = {
                let inner: Vec<Point> = output
                    .vertices
                    .iter()
                    .step_by(2)
                    .map(|vertex| Point::new(vertex.position[0], vertex.position[1]))
                    .collect();
                signed_area(&inner).abs()
            };
            assert!(inner_area < 600.0 && inner_area > 400.0, "{inner_area}");
            assert_eq!(output.vertices[0].color >> 24, 255);
            assert_eq!(output.vertices[1].color >> 24, 0);
        }
    }

    /// A circle is one rounded quad whose radii are its radius.
    #[test]
    fn circle_is_a_rounded_quad() {
        let mut list = list();
        list.circle(Point::new(50.0, 50.0), 10.0, Rgba::WHITE);
        let output = list.finish();
        assert_eq!(output.vertices.len(), 4);
        assert_eq!(output.vertices[0].radii, [10.0; 4]);
        assert_eq!(output.vertices[0].rect_center, [50.0, 50.0]);
        assert_eq!(output.vertices[0].rect_half, [10.0, 10.0]);
        list.begin(Size::new(200.0, 100.0), 1.0, [0.0, 0.0]);
        list.circle_outline(Point::new(50.0, 50.0), 10.0, Rgba::WHITE, 2.0);
        let ring = list.finish();
        assert_eq!(ring.vertices[0].stroke, 2.0);
        assert_eq!(ring.vertices[0].color >> 24, 0);
    }

    /// Linear output decodes colours before packing.
    #[test]
    fn linear_output_decodes_colors() {
        let mut list = list();
        list.set_linear_output(true);
        list.fill_rect(
            Rect::from_xywh(0.0, 0.0, 10.0, 10.0),
            Rgba::new(0.5, 0.5, 0.5, 1.0),
        );
        let output = list.finish();
        let red = output.vertices[0].color & 0xFF;
        assert!(red < 128 / 2, "{red}");
    }

    /// Text writes a glyph quad per visible character, snapped to pixels, and
    /// skips spaces.
    #[test]
    fn text_writes_glyph_quads() {
        let mut system = TextSystem::new();
        let style = crate::text::FontStyle::new(crate::text::FontFamily::Ui, 13.0);
        let run = system.shape("Hi t", style);
        let mut list = list();
        let white = system.atlas().white_pixel();
        list.begin(
            Size::new(200.0, 100.0),
            1.0,
            [white.position.x, white.position.y],
        );
        list.text(&mut system, Point::new(10.3, 20.0), &run, Rgba::WHITE);
        let output = list.finish();
        assert_eq!(output.vertices.len(), 12);
        assert!(
            output
                .vertices
                .iter()
                .all(|vertex| vertex.mode == mode::GLYPH)
        );
        for vertex in &output.vertices {
            assert_eq!(vertex.position[0].fract(), 0.0);
            assert_eq!(vertex.position[1].fract(), 0.0);
        }
        let first = output.vertices[0];
        assert!(first.position[0] >= 10.0 && first.position[1] > 20.0);
        assert_ne!(first.uv, [0.0, 0.0]);
    }

    /// Foreign geometry is placed, scaled and clipped, and draws under the
    /// texture given for it.
    #[test]
    fn foreign_geometry_is_placed_and_clipped() {
        let mut list = DrawList::new(Size::new(200.0, 100.0), 2.0);
        list.push_clip(Rect::from_xywh(0.0, 0.0, 50.0, 100.0));
        let vertices = [
            Vertex {
                position: [10.0, 10.0],
                rect_half: [5.0, 5.0],
                stroke: 1.0,
                ..Vertex::default()
            },
            Vertex {
                position: [20.0, 10.0],
                ..Vertex::default()
            },
            Vertex {
                position: [20.0, 20.0],
                ..Vertex::default()
            },
        ];
        let commands = [Command {
            first_index: 0,
            index_count: 3,
            clip: [0.0, 0.0, 200.0, 100.0],
            texture: 0,
        }];
        list.foreign(&Foreign {
            vertices: &vertices,
            indices: &[0, 1, 2],
            commands: &commands,
            texture: 7,
            origin: Point::new(5.0, 0.0),
            zoom: 1.0,
        });
        let output = list.finish();
        assert_eq!(output.vertices.len(), 3);
        assert_eq!(output.vertices[0].position, [30.0, 20.0]);
        assert_eq!(output.vertices[0].rect_half, [10.0, 10.0]);
        assert_eq!(output.vertices[0].stroke, 2.0);
        assert_eq!(output.indices, vec![0, 1, 2]);
        assert_eq!(output.commands.len(), 1);
        assert_eq!(output.commands[0].texture, 7);
        assert_eq!(output.commands[0].clip, [10.0, 0.0, 100.0, 200.0]);
    }
}
