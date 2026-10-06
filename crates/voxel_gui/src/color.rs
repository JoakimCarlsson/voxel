//! Colours as the editor writes them: sRGB with straight alpha.

/// An sRGB colour with straight alpha, each channel in `0..=1`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rgba {
    /// Red.
    pub r: f32,
    /// Green.
    pub g: f32,
    /// Blue.
    pub b: f32,
    /// Opacity.
    pub a: f32,
}

impl Rgba {
    /// Fully transparent.
    pub const TRANSPARENT: Self = Self::new(0.0, 0.0, 0.0, 0.0);
    /// Opaque white.
    pub const WHITE: Self = Self::new(1.0, 1.0, 1.0, 1.0);
    /// Opaque black.
    pub const BLACK: Self = Self::new(0.0, 0.0, 0.0, 1.0);

    /// A colour from channels already in `0..=1`.
    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    /// An opaque colour from `0xRRGGBB`.
    pub const fn hex(rgb: u32) -> Self {
        Self::hexa((rgb << 8) | 0xFF)
    }

    /// A colour from `0xRRGGBBAA`.
    pub const fn hexa(rgba: u32) -> Self {
        Self::new(
            ((rgba >> 24) & 0xFF) as f32 / 255.0,
            ((rgba >> 16) & 0xFF) as f32 / 255.0,
            ((rgba >> 8) & 0xFF) as f32 / 255.0,
            (rgba & 0xFF) as f32 / 255.0,
        )
    }

    /// The colour with its alpha scaled by `factor`.
    pub const fn alpha(self, factor: f32) -> Self {
        Self::new(self.r, self.g, self.b, self.a * factor)
    }

    /// The colour with its alpha replaced.
    pub const fn with_alpha(self, alpha: f32) -> Self {
        Self::new(self.r, self.g, self.b, alpha)
    }

    /// The colour `amount` of the way towards `other`, channel by channel.
    pub fn mix(self, other: Self, amount: f32) -> Self {
        let lerp = |a: f32, b: f32| a + (b - a) * amount;
        Self::new(
            lerp(self.r, other.r),
            lerp(self.g, other.g),
            lerp(self.b, other.b),
            lerp(self.a, other.a),
        )
    }

    /// Whether the colour draws nothing.
    pub fn is_transparent(&self) -> bool {
        self.a <= f32::EPSILON
    }

    /// The colour with its channels decoded from sRGB to linear light, for a
    /// target that encodes on write.
    pub fn to_linear(self) -> Self {
        let decode = |value: f32| {
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        Self::new(decode(self.r), decode(self.g), decode(self.b), self.a)
    }

    /// The colour packed into eight bits a channel with red in the lowest
    /// byte, as the interface vertices hold it.
    pub fn pack(self) -> u32 {
        let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u32;
        channel(self.r) | (channel(self.g) << 8) | (channel(self.b) << 16) | (channel(self.a) << 24)
    }
}

/// How a rectangle is filled.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fill {
    /// One colour.
    Solid(Rgba),
    /// Blends from the first colour at the top to the second at the bottom.
    Vertical(Rgba, Rgba),
    /// Blends from the first colour at the left to the second at the right.
    Horizontal(Rgba, Rgba),
}

impl Fill {
    /// Nothing drawn.
    pub const NONE: Self = Self::Solid(Rgba::TRANSPARENT);

    /// Whether the fill draws nothing.
    pub fn is_transparent(&self) -> bool {
        match self {
            Self::Solid(color) => color.is_transparent(),
            Self::Vertical(a, b) | Self::Horizontal(a, b) => {
                a.is_transparent() && b.is_transparent()
            }
        }
    }

    /// The colours of the corners top left, top right, bottom right, bottom
    /// left.
    pub fn corner_colors(&self) -> [Rgba; 4] {
        match *self {
            Self::Solid(color) => [color; 4],
            Self::Vertical(top, bottom) => [top, top, bottom, bottom],
            Self::Horizontal(left, right) => [left, right, right, left],
        }
    }

    /// The fill with every colour mapped.
    pub fn map(self, f: impl Fn(Rgba) -> Rgba) -> Self {
        match self {
            Self::Solid(color) => Self::Solid(f(color)),
            Self::Vertical(a, b) => Self::Vertical(f(a), f(b)),
            Self::Horizontal(a, b) => Self::Horizontal(f(a), f(b)),
        }
    }
}

impl From<Rgba> for Fill {
    /// A solid fill of one colour.
    fn from(color: Rgba) -> Self {
        Self::Solid(color)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Hex colours decode into the right channels.
    #[test]
    fn hex_decodes() {
        let color = Rgba::hex(0xD99A4E);
        assert!((color.r - 217.0 / 255.0).abs() < 1e-6);
        assert!((color.g - 154.0 / 255.0).abs() < 1e-6);
        assert!((color.b - 78.0 / 255.0).abs() < 1e-6);
        assert_eq!(color.a, 1.0);
    }

    /// Packing puts red in the lowest byte.
    #[test]
    fn pack_red_lowest() {
        assert_eq!(Rgba::new(1.0, 0.0, 0.0, 1.0).pack(), 0xFF00_00FF);
        assert_eq!(Rgba::new(0.0, 0.0, 1.0, 0.0).pack(), 0x00FF_0000);
    }

    /// Linear decoding keeps black and white fixed.
    #[test]
    fn linear_endpoints() {
        assert_eq!(Rgba::BLACK.to_linear(), Rgba::BLACK);
        assert!((Rgba::WHITE.to_linear().r - 1.0).abs() < 1e-6);
        assert!(Rgba::new(0.5, 0.5, 0.5, 1.0).to_linear().r < 0.25);
    }

    /// A vertical gradient colours the corners by row.
    #[test]
    fn gradient_corners() {
        let top = Rgba::WHITE;
        let bottom = Rgba::BLACK;
        let corners = Fill::Vertical(top, bottom).corner_colors();
        assert_eq!(corners, [top, top, bottom, bottom]);
    }
}
