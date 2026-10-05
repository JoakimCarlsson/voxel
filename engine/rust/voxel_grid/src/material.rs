//! The palette entry of a voxel.

/// A linear RGB colour.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct Color {
    /// The red channel.
    pub r: f32,
    /// The green channel.
    pub g: f32,
    /// The blue channel.
    pub b: f32,
}

/// Physical and shading properties of a palette entry, laid out as the C++
/// `Material`.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct Material {
    /// The albedo.
    pub color: Color,
    /// The density in kilograms per cubic metre.
    pub density: f32,
    /// The stress in pascals the material withstands; infinite never breaks.
    pub strength: f32,
    /// The friction coefficient.
    pub friction: f32,
    /// The restitution coefficient.
    pub restitution: f32,
    /// The rolling resistance.
    pub rolling_resistance: f32,
    /// The emitted light.
    pub emissive: f32,
    /// The surface roughness.
    pub roughness: f32,
    /// The metallic factor.
    pub metallic: f32,
    /// The transmission factor.
    pub transmission: f32,
}

impl Default for Material {
    /// A white, one tonne per cubic metre, unbreakable material.
    fn default() -> Self {
        Self {
            color: Color {
                r: 1.0,
                g: 1.0,
                b: 1.0,
            },
            density: 1000.0,
            strength: f32::INFINITY,
            friction: 0.6,
            restitution: 0.0,
            rolling_resistance: 0.0,
            emissive: 0.0,
            roughness: 1.0,
            metallic: 0.0,
            transmission: 0.0,
        }
    }
}
