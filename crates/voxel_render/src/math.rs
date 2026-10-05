//! The small value types the frame carries beside `voxel_math`'s vectors and
//! transforms: a two-component vector, a linear colour and a column-major 4x4
//! matrix, each laid out as the C++ engine lays it out.

use voxel_math::Vec3;

/// A two-component float vector.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec2 {
    /// The x component.
    pub x: f32,
    /// The y component.
    pub y: f32,
}

impl Vec2 {
    /// Creates a vector from its components.
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    /// The components as an array.
    pub const fn to_array(self) -> [f32; 2] {
        [self.x, self.y]
    }
}

/// A linear RGB colour.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    /// Red.
    pub r: f32,
    /// Green.
    pub g: f32,
    /// Blue.
    pub b: f32,
}

impl Color {
    /// White, the default of a colour.
    pub const WHITE: Self = Self::new(1.0, 1.0, 1.0);

    /// Creates a colour from its channels.
    pub const fn new(r: f32, g: f32, b: f32) -> Self {
        Self { r, g, b }
    }

    /// The channels as a vector.
    pub const fn to_vec3(self) -> Vec3 {
        Vec3::new(self.r, self.g, self.b)
    }
}

impl Default for Color {
    /// Returns white, as the C++ colour does.
    fn default() -> Self {
        Self::WHITE
    }
}

/// A 4x4 float matrix stored column-major.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mat4 {
    /// The sixteen elements, column after column.
    pub m: [f32; 16],
}

impl Mat4 {
    /// The identity matrix.
    pub const IDENTITY: Self = Self {
        m: [
            1.0, 0.0, 0.0, 0.0, //
            0.0, 1.0, 0.0, 0.0, //
            0.0, 0.0, 1.0, 0.0, //
            0.0, 0.0, 0.0, 1.0,
        ],
    };

    /// The columns as arrays, the form a WGSL `mat4x4<f32>` is written in.
    pub fn to_cols_array_2d(&self) -> [[f32; 4]; 4] {
        let m = &self.m;
        [
            [m[0], m[1], m[2], m[3]],
            [m[4], m[5], m[6], m[7]],
            [m[8], m[9], m[10], m[11]],
            [m[12], m[13], m[14], m[15]],
        ]
    }

    /// The matrix with its second row negated, which turns the Vulkan clip
    /// space of the C++ renderer, Y down, into wgpu's, Y up; depth is untouched.
    pub fn flip_clip_y(&self) -> Self {
        let mut result = *self;
        for column in 0..4 {
            result.m[column * 4 + 1] = -result.m[column * 4 + 1];
        }
        result
    }

    /// The four clip coordinates of a point, each summed as
    /// `m[r] * x + m[4 + r] * y + m[8 + r] * z + m[12 + r]`.
    pub fn transform_point4(&self, point: Vec3) -> [f32; 4] {
        let m = &self.m;
        let row = |r: usize| m[r] * point.x + m[4 + r] * point.y + m[8 + r] * point.z + m[12 + r];
        [row(0), row(1), row(2), row(3)]
    }
}

impl Default for Mat4 {
    /// Returns the zero matrix, as the C++ matrix does.
    fn default() -> Self {
        Self { m: [0.0; 16] }
    }
}
