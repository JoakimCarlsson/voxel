//! A TrueType reader and rasteriser: the tables a UI font needs (character
//! map, outlines, metrics and kerning) and glyph coverage bitmaps, with the
//! lookups and the metrics of stb_truetype.

/// A TrueType font held in memory.
pub struct Font {
    /// The font file.
    data: Vec<u8>,
    /// The offset of the character map subtable in use, or zero.
    index_map: usize,
    /// The offset of the `loca` table.
    loca: usize,
    /// The offset of the `glyf` table.
    glyf: usize,
    /// The offset of the `hmtx` table.
    hmtx: usize,
    /// The offset of the `kern` table, or zero.
    kern: usize,
    /// The offset of the `GPOS` table, or zero.
    gpos: usize,
    /// How many glyphs the font has.
    glyph_count: u32,
    /// Whether `loca` holds 32-bit offsets.
    long_loca: bool,
    /// How many horizontal metrics `hmtx` holds.
    metric_count: u32,
    /// The ascent in font units.
    ascent: i32,
    /// The descent in font units; negative below the baseline.
    descent: i32,
    /// The gap between lines in font units.
    line_gap: i32,
    /// How many font units make one em.
    units_per_em: i32,
}

/// One point of an outline in font units.
#[derive(Clone, Copy)]
struct Point {
    /// The horizontal position.
    x: f32,
    /// The vertical position, up.
    y: f32,
    /// Whether the point is on the curve.
    on: bool,
}

/// What a glyph looks like once drawn.
pub struct Bitmap {
    /// The width in pixels.
    pub width: u32,
    /// The height in pixels.
    pub height: u32,
    /// The offset of the left edge from the pen.
    pub offset_x: i32,
    /// The offset of the top edge from the baseline, down.
    pub offset_y: i32,
    /// Eight-bit coverage, row by row.
    pub pixels: Vec<u8>,
}

/// How many levels a curve is subdivided at most.
const MAX_CURVE_DEPTH: u32 = 16;
/// How far a flattened curve may stray from the curve, in pixels.
const FLATNESS_PIXELS: f32 = 0.35;

impl Font {
    /// Reads a font from its file bytes, or `None` when it is not a usable
    /// TrueType font.
    pub fn parse(data: Vec<u8>) -> Option<Self> {
        let base = if data.get(..4) == Some(b"ttcf") {
            be32(&data, 12) as usize
        } else {
            0
        };
        let mut font = Self {
            data,
            index_map: 0,
            loca: 0,
            glyf: 0,
            hmtx: 0,
            kern: 0,
            gpos: 0,
            glyph_count: 0xFFFF,
            long_loca: false,
            metric_count: 0,
            ascent: 0,
            descent: 0,
            line_gap: 0,
            units_per_em: 1000,
        };
        let cmap = font.table(base, b"cmap")?;
        font.loca = font.table(base, b"loca")?;
        let head = font.table(base, b"head")?;
        font.glyf = font.table(base, b"glyf")?;
        let hhea = font.table(base, b"hhea")?;
        font.hmtx = font.table(base, b"hmtx")?;
        font.kern = font.table(base, b"kern").unwrap_or(0);
        font.gpos = font.table(base, b"GPOS").unwrap_or(0);
        if let Some(maxp) = font.table(base, b"maxp") {
            font.glyph_count = u32::from(be16(&font.data, maxp + 4));
        }
        font.long_loca = be16(&font.data, head + 50) != 0;
        font.units_per_em = i32::from(be16(&font.data, head + 18)).max(1);
        font.ascent = i32::from(be16s(&font.data, hhea + 4));
        font.descent = i32::from(be16s(&font.data, hhea + 6));
        font.line_gap = i32::from(be16s(&font.data, hhea + 8));
        font.metric_count = u32::from(be16(&font.data, hhea + 34));
        let records = usize::from(be16(&font.data, cmap + 2));
        for index in 0..records {
            let record = cmap + 4 + 8 * index;
            let platform = be16(&font.data, record);
            let encoding = be16(&font.data, record + 2);
            let usable = match platform {
                3 => encoding == 1 || encoding == 10,
                0 => true,
                _ => false,
            };
            if usable {
                font.index_map = cmap + be32(&font.data, record + 4) as usize;
            }
        }
        if font.index_map == 0 {
            return None;
        }
        Some(font)
    }

    /// The offset of a table in the font.
    fn table(&self, base: usize, tag: &[u8; 4]) -> Option<usize> {
        let count = usize::from(be16(&self.data, base + 4));
        for index in 0..count {
            let entry = base + 12 + 16 * index;
            if self.data.get(entry..entry + 4) == Some(tag.as_slice()) {
                return Some(be32(&self.data, entry + 8) as usize);
            }
        }
        None
    }

    /// The ascent, descent and line gap in font units.
    pub fn vertical_metrics(&self) -> (i32, i32, i32) {
        (self.ascent, self.descent, self.line_gap)
    }

    /// How many font units make one em.
    pub fn units_per_em(&self) -> i32 {
        self.units_per_em
    }

    /// The scale that makes the ascent and descent `pixels` tall.
    pub fn scale_for_pixel_height(&self, pixels: f32) -> f32 {
        let height = self.ascent - self.descent;
        pixels / height as f32
    }

    /// The glyph a code point maps to; zero when the font has none.
    pub fn glyph_index(&self, code: u32) -> u32 {
        let data = &self.data;
        let map = self.index_map;
        match be16(data, map) {
            0 => {
                let length = u32::from(be16(data, map + 2));
                if code < length.saturating_sub(6) {
                    u32::from(data.get(map + 6 + code as usize).copied().unwrap_or(0))
                } else {
                    0
                }
            }
            6 => {
                let first = u32::from(be16(data, map + 6));
                let count = u32::from(be16(data, map + 8));
                if code >= first && code < first + count {
                    u32::from(be16(data, map + 10 + (code - first) as usize * 2))
                } else {
                    0
                }
            }
            4 => self.glyph_index_format4(code),
            12 | 13 => self.glyph_index_format12(code),
            _ => 0,
        }
    }

    /// Format 4: segments of the basic multilingual plane.
    fn glyph_index_format4(&self, code: u32) -> u32 {
        let data = &self.data;
        let map = self.index_map;
        if code > 0xFFFF {
            return 0;
        }
        let segments = usize::from(be16(data, map + 6)) >> 1;
        let search_range = usize::from(be16(data, map + 8)) >> 1;
        let entry_selector = u32::from(be16(data, map + 10));
        let range_shift = usize::from(be16(data, map + 12)) >> 1;
        let end_count = map + 14;
        let mut search = end_count;
        if code >= u32::from(be16(data, search + range_shift * 2)) {
            search += range_shift * 2;
        }
        search -= 2;
        let mut selector = entry_selector;
        let mut range = search_range;
        while selector > 0 {
            range >>= 1;
            if code > u32::from(be16(data, search + range * 2 + 2)) {
                search += range * 2;
            }
            selector -= 1;
        }
        search += 2;
        let item = (search - end_count) >> 1;
        let start = u32::from(be16(data, map + 14 + segments * 2 + 2 + 2 * item));
        let end = u32::from(be16(data, map + 14 + 2 * item));
        if code < start || code > end {
            return 0;
        }
        let offset = usize::from(be16(data, map + 16 + segments * 6 + 2 * item));
        if offset == 0 {
            let delta = be16s(data, map + 14 + segments * 4 + 2 + 2 * item);
            return (code as i32 + i32::from(delta)) as u32 & 0xFFFF;
        }
        u32::from(be16(
            data,
            offset + ((code - start) as usize) * 2 + map + 16 + segments * 6 + 2 * item,
        ))
    }

    /// Formats 12 and 13: groups of the whole code space.
    fn glyph_index_format12(&self, code: u32) -> u32 {
        let data = &self.data;
        let map = self.index_map;
        let format = be16(data, map);
        let mut low = 0_i64;
        let mut high = i64::from(be32(data, map + 12)) - 1;
        while low <= high {
            let middle = (low + high) >> 1;
            let group = map + 16 + middle as usize * 12;
            let start = be32(data, group);
            let end = be32(data, group + 4);
            if code < start {
                high = middle - 1;
            } else if code > end {
                low = middle + 1;
            } else {
                let first = be32(data, group + 8);
                return if format == 12 {
                    first + code - start
                } else {
                    first
                };
            }
        }
        0
    }

    /// The advance width and left bearing of a glyph in font units.
    pub fn glyph_metrics(&self, glyph: u32) -> (i32, i32) {
        let data = &self.data;
        if glyph < self.metric_count {
            let at = self.hmtx + 4 * glyph as usize;
            (i32::from(be16(data, at)), i32::from(be16s(data, at + 2)))
        } else {
            let last = self.hmtx + 4 * (self.metric_count.saturating_sub(1)) as usize;
            let bearing = self.hmtx
                + 4 * self.metric_count as usize
                + 2 * (glyph - self.metric_count) as usize;
            (i32::from(be16(data, last)), i32::from(be16s(data, bearing)))
        }
    }

    /// The offset of a glyph's data, or `None` for a glyph with no outline.
    fn glyph_offset(&self, glyph: u32) -> Option<usize> {
        if glyph >= self.glyph_count {
            return None;
        }
        let (start, end) = if self.long_loca {
            let at = self.loca + glyph as usize * 4;
            (be32(&self.data, at), be32(&self.data, at + 4))
        } else {
            let at = self.loca + glyph as usize * 2;
            (
                u32::from(be16(&self.data, at)) * 2,
                u32::from(be16(&self.data, at + 2)) * 2,
            )
        };
        if start == end {
            None
        } else {
            Some(self.glyf + start as usize)
        }
    }

    /// The kerning between two glyphs in font units.
    pub fn kern_advance(&self, first: u32, second: u32) -> i32 {
        if self.gpos != 0 {
            self.gpos_advance(first, second)
        } else if self.kern != 0 {
            self.kern_table_advance(first, second)
        } else {
            0
        }
    }

    /// The pair adjustment of the first horizontal table of `kern`.
    fn kern_table_advance(&self, first: u32, second: u32) -> i32 {
        let data = &self.data;
        let kern = self.kern;
        if be16(data, kern + 2) < 1 || be16(data, kern + 8) != 1 {
            return 0;
        }
        let needle = (first << 16) | second;
        let mut low = 0_i64;
        let mut high = i64::from(be16(data, kern + 10)) - 1;
        while low <= high {
            let middle = (low + high) >> 1;
            let straw = be32(data, kern + 18 + middle as usize * 6);
            if needle < straw {
                high = middle - 1;
            } else if needle > straw {
                low = middle + 1;
            } else {
                return i32::from(be16s(data, kern + 22 + middle as usize * 6));
            }
        }
        0
    }

    /// The coverage index of a glyph in a coverage table, or -1.
    fn coverage_index(&self, table: usize, glyph: u32) -> i32 {
        let data = &self.data;
        match be16(data, table) {
            1 => {
                let count = i64::from(be16(data, table + 2));
                let (mut low, mut high) = (0_i64, count - 1);
                while low <= high {
                    let middle = (low + high) >> 1;
                    let straw = u32::from(be16(data, table + 4 + 2 * middle as usize));
                    if glyph < straw {
                        high = middle - 1;
                    } else if glyph > straw {
                        low = middle + 1;
                    } else {
                        return middle as i32;
                    }
                }
                -1
            }
            2 => {
                let count = i64::from(be16(data, table + 2));
                let (mut low, mut high) = (0_i64, count - 1);
                while low <= high {
                    let middle = (low + high) >> 1;
                    let record = table + 4 + 6 * middle as usize;
                    let start = u32::from(be16(data, record));
                    let end = u32::from(be16(data, record + 2));
                    if glyph < start {
                        high = middle - 1;
                    } else if glyph > end {
                        low = middle + 1;
                    } else {
                        return i32::from(be16(data, record + 4)) + glyph as i32 - start as i32;
                    }
                }
                -1
            }
            _ => -1,
        }
    }

    /// The class of a glyph in a class definition table.
    fn glyph_class(&self, table: usize, glyph: u32) -> i32 {
        let data = &self.data;
        match be16(data, table) {
            1 => {
                let start = u32::from(be16(data, table + 2));
                let count = u32::from(be16(data, table + 4));
                if glyph >= start && glyph < start + count {
                    i32::from(be16(data, table + 6 + 2 * (glyph - start) as usize))
                } else {
                    0
                }
            }
            2 => {
                let count = i64::from(be16(data, table + 2));
                let (mut low, mut high) = (0_i64, count - 1);
                while low <= high {
                    let middle = (low + high) >> 1;
                    let record = table + 4 + 6 * middle as usize;
                    let start = u32::from(be16(data, record));
                    let end = u32::from(be16(data, record + 2));
                    if glyph < start {
                        high = middle - 1;
                    } else if glyph > end {
                        low = middle + 1;
                    } else {
                        return i32::from(be16(data, record + 4));
                    }
                }
                0
            }
            _ => -1,
        }
    }

    /// The horizontal pair adjustment of the first matching `GPOS` subtable.
    fn gpos_advance(&self, first: u32, second: u32) -> i32 {
        let data = &self.data;
        let gpos = self.gpos;
        if be16(data, gpos) != 1 || be16(data, gpos + 2) != 0 {
            return 0;
        }
        let list = gpos + usize::from(be16(data, gpos + 8));
        let lookups = usize::from(be16(data, list));
        for lookup_index in 0..lookups {
            let lookup = list + usize::from(be16(data, list + 2 + 2 * lookup_index));
            let kind = be16(data, lookup);
            let subtables = usize::from(be16(data, lookup + 4));
            if kind != 2 {
                continue;
            }
            for subtable_index in 0..subtables {
                let table = lookup + usize::from(be16(data, lookup + 6 + 2 * subtable_index));
                let format = be16(data, table);
                let coverage = table + usize::from(be16(data, table + 2));
                let coverage_index = self.coverage_index(coverage, first);
                if coverage_index == -1 {
                    continue;
                }
                let value1 = be16(data, table + 4);
                let value2 = be16(data, table + 6);
                match format {
                    1 => {
                        if value1 != 4 || value2 != 0 {
                            return 0;
                        }
                        let set_count = i32::from(be16(data, table + 8));
                        let set = table
                            + usize::from(be16(data, table + 10 + 2 * coverage_index as usize));
                        let pairs = i64::from(be16(data, set));
                        if coverage_index >= set_count {
                            return 0;
                        }
                        let (mut low, mut high) = (0_i64, pairs - 1);
                        while low <= high {
                            let middle = (low + high) >> 1;
                            let pair = set + 2 + 4 * middle as usize;
                            let straw = u32::from(be16(data, pair));
                            if second < straw {
                                high = middle - 1;
                            } else if second > straw {
                                low = middle + 1;
                            } else {
                                return i32::from(be16s(data, pair + 2));
                            }
                        }
                    }
                    2 => {
                        if value1 != 4 || value2 != 0 {
                            return 0;
                        }
                        let class1 =
                            self.glyph_class(table + usize::from(be16(data, table + 8)), first);
                        let class2 =
                            self.glyph_class(table + usize::from(be16(data, table + 10)), second);
                        let class1_count = i32::from(be16(data, table + 12));
                        let class2_count = i32::from(be16(data, table + 14));
                        if class1 < 0 || class1 >= class1_count {
                            return 0;
                        }
                        if class2 < 0 || class2 >= class2_count {
                            return 0;
                        }
                        let records = table + 16;
                        let row = records + 2 * (class1 * class2_count) as usize;
                        return i32::from(be16s(data, row + 2 * class2 as usize));
                    }
                    _ => return 0,
                }
            }
        }
        0
    }

    /// The outline of a glyph as closed contours of points in font units.
    fn outline(&self, glyph: u32, depth: u32) -> Vec<Vec<Point>> {
        let Some(at) = self.glyph_offset(glyph) else {
            return Vec::new();
        };
        let data = &self.data;
        let contours = be16s(data, at);
        if contours >= 0 {
            return self.simple_outline(at, contours as usize);
        }
        if depth > 8 {
            return Vec::new();
        }
        let mut result = Vec::new();
        let mut cursor = at + 10;
        loop {
            let flags = be16(data, cursor);
            let component = u32::from(be16(data, cursor + 2));
            cursor += 4;
            let mut matrix = [1.0_f32, 0.0, 0.0, 1.0, 0.0, 0.0];
            if flags & 2 != 0 {
                if flags & 1 != 0 {
                    matrix[4] = f32::from(be16s(data, cursor));
                    matrix[5] = f32::from(be16s(data, cursor + 2));
                    cursor += 4;
                } else {
                    matrix[4] = f32::from(data.get(cursor).copied().unwrap_or(0) as i8);
                    matrix[5] = f32::from(data.get(cursor + 1).copied().unwrap_or(0) as i8);
                    cursor += 2;
                }
            } else {
                return Vec::new();
            }
            if flags & (1 << 3) != 0 {
                let scale = f32::from(be16s(data, cursor)) / 16384.0;
                matrix[0] = scale;
                matrix[3] = scale;
                cursor += 2;
            } else if flags & (1 << 6) != 0 {
                matrix[0] = f32::from(be16s(data, cursor)) / 16384.0;
                matrix[3] = f32::from(be16s(data, cursor + 2)) / 16384.0;
                cursor += 4;
            } else if flags & (1 << 7) != 0 {
                matrix[0] = f32::from(be16s(data, cursor)) / 16384.0;
                matrix[1] = f32::from(be16s(data, cursor + 2)) / 16384.0;
                matrix[2] = f32::from(be16s(data, cursor + 4)) / 16384.0;
                matrix[3] = f32::from(be16s(data, cursor + 6)) / 16384.0;
                cursor += 8;
            }
            let m = (matrix[0] * matrix[0] + matrix[1] * matrix[1]).sqrt();
            let n = (matrix[2] * matrix[2] + matrix[3] * matrix[3]).sqrt();
            for mut contour in self.outline(component, depth + 1) {
                for point in &mut contour {
                    let (x, y) = (point.x, point.y);
                    point.x = m * (matrix[0] * x + matrix[2] * y + matrix[4]);
                    point.y = n * (matrix[1] * x + matrix[3] * y + matrix[5]);
                }
                result.push(contour);
            }
            if flags & (1 << 5) == 0 {
                break;
            }
        }
        result
    }

    /// The contours of a simple glyph.
    fn simple_outline(&self, at: usize, contours: usize) -> Vec<Vec<Point>> {
        let data = &self.data;
        if contours == 0 {
            return Vec::new();
        }
        let ends = at + 10;
        let point_count = usize::from(be16(data, ends + (contours - 1) * 2)) + 1;
        let instruction_length = usize::from(be16(data, ends + contours * 2));
        let mut cursor = ends + contours * 2 + 2 + instruction_length;
        let mut flags = Vec::with_capacity(point_count);
        while flags.len() < point_count {
            let flag = data.get(cursor).copied().unwrap_or(0);
            cursor += 1;
            flags.push(flag);
            if flag & 8 != 0 {
                let repeat = data.get(cursor).copied().unwrap_or(0);
                cursor += 1;
                for _ in 0..repeat {
                    if flags.len() < point_count {
                        flags.push(flag);
                    }
                }
            }
        }
        let mut read_axis = |short_bit: u8, same_bit: u8| -> Vec<i32> {
            let mut values = Vec::with_capacity(point_count);
            let mut value = 0_i32;
            for flag in &flags {
                if flag & short_bit != 0 {
                    let delta = i32::from(data.get(cursor).copied().unwrap_or(0));
                    cursor += 1;
                    value += if flag & same_bit != 0 { delta } else { -delta };
                } else if flag & same_bit == 0 {
                    value += i32::from(be16s(data, cursor));
                    cursor += 2;
                }
                values.push(value);
            }
            values
        };
        let xs = read_axis(2, 16);
        let ys = read_axis(4, 32);
        let mut result = Vec::new();
        let mut start = 0_usize;
        for contour in 0..contours {
            let end = usize::from(be16(data, ends + contour * 2)) + 1;
            let points: Vec<Point> = (start..end.min(point_count))
                .map(|index| Point {
                    x: xs.get(index).copied().unwrap_or(0) as f32,
                    y: ys.get(index).copied().unwrap_or(0) as f32,
                    on: flags.get(index).is_some_and(|flag| flag & 1 != 0),
                })
                .collect();
            start = end;
            if points.len() >= 2 {
                result.push(points);
            }
        }
        result
    }

    /// The box a glyph's outline fits in, in font units: left, bottom, right, top.
    fn glyph_box(&self, glyph: u32) -> Option<(i32, i32, i32, i32)> {
        let at = self.glyph_offset(glyph)?;
        Some((
            i32::from(be16s(&self.data, at + 2)),
            i32::from(be16s(&self.data, at + 4)),
            i32::from(be16s(&self.data, at + 6)),
            i32::from(be16s(&self.data, at + 8)),
        ))
    }

    /// Draws a glyph at a scale into a coverage bitmap; `None` for a glyph
    /// with no outline.
    pub fn rasterize(&self, glyph: u32, scale: f32) -> Option<Bitmap> {
        let (left, bottom, right, top) = self.glyph_box(glyph)?;
        let x0 = (left as f32 * scale).floor() as i32;
        let y0 = (-(top as f32) * scale).floor() as i32;
        let x1 = (right as f32 * scale).ceil() as i32;
        let y1 = (-(bottom as f32) * scale).ceil() as i32;
        let width = (x1 - x0).max(0) as u32;
        let height = (y1 - y0).max(0) as u32;
        if width == 0 || height == 0 {
            return Some(Bitmap {
                width,
                height,
                offset_x: x0,
                offset_y: y0,
                pixels: Vec::new(),
            });
        }
        let mut raster = Raster::new(width as usize, height as usize);
        let flatness = (FLATNESS_PIXELS / scale) * (FLATNESS_PIXELS / scale);
        for contour in self.outline(glyph, 0) {
            let mut points = flatten(&contour, flatness);
            for point in &mut points {
                point.0 = point.0 * scale - x0 as f32;
                point.1 = -point.1 * scale - y0 as f32;
            }
            for pair in points.windows(2) {
                raster.line(pair[0], pair[1]);
            }
            if let (Some(first), Some(last)) = (points.first(), points.last()) {
                raster.line(*last, *first);
            }
        }
        Some(Bitmap {
            width,
            height,
            offset_x: x0,
            offset_y: y0,
            pixels: raster.coverage(),
        })
    }
}

/// The midpoint of two points.
fn midpoint(a: Point, b: Point) -> Point {
    Point {
        x: (a.x + b.x) * 0.5,
        y: (a.y + b.y) * 0.5,
        on: true,
    }
}

/// A closed contour as a polyline, its curves subdivided until they stray less
/// than `flatness_squared` from the curve.
fn flatten(contour: &[Point], flatness_squared: f32) -> Vec<(f32, f32)> {
    let count = contour.len();
    let Some(start_index) = contour.iter().position(|point| point.on) else {
        let first = midpoint(contour[0], contour[count - 1]);
        let mut ring = vec![first];
        ring.extend_from_slice(contour);
        return flatten_ring(&ring, flatness_squared);
    };
    let mut ring: Vec<Point> = Vec::with_capacity(count);
    for offset in 0..count {
        ring.push(contour[(start_index + offset) % count]);
    }
    flatten_ring(&ring, flatness_squared)
}

/// Flattens a contour whose first point is on the curve.
fn flatten_ring(ring: &[Point], flatness_squared: f32) -> Vec<(f32, f32)> {
    let mut out = vec![(ring[0].x, ring[0].y)];
    let mut current = ring[0];
    let mut index = 1;
    let count = ring.len();
    while index <= count {
        let next = ring[index % count];
        if next.on {
            out.push((next.x, next.y));
            current = next;
            index += 1;
        } else {
            let after = ring[(index + 1) % count];
            let end = if after.on {
                after
            } else {
                midpoint(next, after)
            };
            curve(&mut out, current, next, end, flatness_squared, 0);
            current = end;
            index += if after.on { 2 } else { 1 };
        }
    }
    out
}

/// Appends a quadratic curve as line segments.
fn curve(out: &mut Vec<(f32, f32)>, p0: Point, p1: Point, p2: Point, flatness: f32, depth: u32) {
    let mx = (p0.x + 2.0 * p1.x + p2.x) / 4.0;
    let my = (p0.y + 2.0 * p1.y + p2.y) / 4.0;
    let dx = (p0.x + p2.x) / 2.0 - mx;
    let dy = (p0.y + p2.y) / 2.0 - my;
    if depth < MAX_CURVE_DEPTH && dx * dx + dy * dy > flatness {
        let a = Point {
            x: (p0.x + p1.x) / 2.0,
            y: (p0.y + p1.y) / 2.0,
            on: false,
        };
        let b = Point {
            x: (p1.x + p2.x) / 2.0,
            y: (p1.y + p2.y) / 2.0,
            on: false,
        };
        let m = Point {
            x: mx,
            y: my,
            on: true,
        };
        curve(out, p0, a, m, flatness, depth + 1);
        curve(out, m, b, p2, flatness, depth + 1);
    } else {
        out.push((p2.x, p2.y));
    }
}

/// An accumulation buffer that turns edges into exact pixel coverage.
struct Raster {
    /// The width in pixels.
    width: usize,
    /// The height in pixels.
    height: usize,
    /// The signed area each pixel adds to the running sum of its row.
    area: Vec<f32>,
}

impl Raster {
    /// A blank raster.
    fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            area: vec![0.0; (width + 2) * height],
        }
    }

    /// Adds the edge from `p0` to `p1`.
    fn line(&mut self, p0: (f32, f32), p1: (f32, f32)) {
        if p0.1 == p1.1 {
            return;
        }
        let (direction, p0, p1) = if p0.1 < p1.1 {
            (1.0_f32, p0, p1)
        } else {
            (-1.0_f32, p1, p0)
        };
        let dxdy = (p1.0 - p0.0) / (p1.1 - p0.1);
        let mut x = p0.0;
        if p0.1 < 0.0 {
            x -= p0.1 * dxdy;
        }
        let stride = self.width + 2;
        let top = p0.1.max(0.0) as usize;
        let bottom = self.height.min(p1.1.ceil().max(0.0) as usize);
        let limit = self.width as f32;
        for y in top..bottom {
            let row = y * stride;
            let dy = ((y + 1) as f32).min(p1.1) - (y as f32).max(p0.1);
            let next = x + dxdy * dy;
            let d = dy * direction;
            let (mut a, mut b) = if x < next { (x, next) } else { (next, x) };
            a = a.clamp(0.0, limit);
            b = b.clamp(0.0, limit);
            let a_floor = a.floor();
            let a_index = a_floor as usize;
            let b_ceil = b.ceil();
            let b_index = b_ceil as usize;
            if b_index <= a_index + 1 {
                let mean = 0.5 * (a + b) - a_floor;
                self.add(row + a_index, d - d * mean);
                self.add(row + a_index + 1, d * mean);
            } else {
                let s = 1.0 / (b - a);
                let a_fraction = a - a_floor;
                let a0 = 0.5 * s * (1.0 - a_fraction) * (1.0 - a_fraction);
                let b_fraction = b - b_ceil + 1.0;
                let am = 0.5 * s * b_fraction * b_fraction;
                self.add(row + a_index, d * a0);
                if b_index == a_index + 2 {
                    self.add(row + a_index + 1, d * (1.0 - a0 - am));
                } else {
                    let a1 = s * (1.5 - a_fraction);
                    self.add(row + a_index + 1, d * (a1 - a0));
                    for column in a_index + 2..b_index - 1 {
                        self.add(row + column, d * s);
                    }
                    let a2 = a1 + (b_index - a_index - 3) as f32 * s;
                    self.add(row + b_index - 1, d * (1.0 - a2 - am));
                }
                self.add(row + b_index, d * am);
            }
            x = next;
        }
    }

    /// Adds to one cell of the buffer.
    fn add(&mut self, index: usize, value: f32) {
        if let Some(cell) = self.area.get_mut(index) {
            *cell += value;
        }
    }

    /// The coverage of every pixel, eight bits each.
    fn coverage(&self) -> Vec<u8> {
        let stride = self.width + 2;
        let mut pixels = Vec::with_capacity(self.width * self.height);
        for row in 0..self.height {
            let mut sum = 0.0_f32;
            for column in 0..self.width {
                sum += self.area.get(row * stride + column).copied().unwrap_or(0.0);
                pixels.push((sum.abs().min(1.0) * 255.0 + 0.5) as u8);
            }
        }
        pixels
    }
}

/// An unsigned 16-bit big-endian value; zero past the end.
fn be16(data: &[u8], at: usize) -> u16 {
    match data.get(at..at + 2) {
        Some(bytes) => u16::from_be_bytes([bytes[0], bytes[1]]),
        None => 0,
    }
}

/// A signed 16-bit big-endian value; zero past the end.
fn be16s(data: &[u8], at: usize) -> i16 {
    be16(data, at) as i16
}

/// An unsigned 32-bit big-endian value; zero past the end.
fn be32(data: &[u8], at: usize) -> u32 {
    match data.get(at..at + 4) {
        Some(bytes) => u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
        None => 0,
    }
}
