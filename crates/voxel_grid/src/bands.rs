//! The palette bands: which material family a palette id belongs to and the
//! default properties of each family.

use crate::material::{Color, Material};

/// The material families, selected by palette band.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum MaterialType {
    /// Id 0, no voxel.
    Empty,
    /// Visible but without mass or collision.
    Unphysical,
    /// Leaves and grass.
    Foliage,
    /// Glass.
    Glass,
    /// Ice.
    Ice,
    /// Plastic.
    Plastic,
    /// Wood.
    Wood,
    /// Dirt.
    Dirt,
    /// Plaster.
    Plaster,
    /// Brick.
    Brick,
    /// Concrete.
    Concrete,
    /// Soft metal.
    WeakMetal,
    /// Hard metal.
    HardMetal,
    /// Heavy metal.
    HeavyMetal,
    /// Rock.
    Rock,
    /// Never breaks.
    Unbreakable,
}

/// The number of material types.
pub const MATERIAL_TYPE_COUNT: usize = 16;

/// A palette range ending at `last` (inclusive) that belongs to a material type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MaterialBand {
    /// The last palette id of the band.
    pub last: u8,
    /// The family of the band.
    pub kind: MaterialType,
}

/// The palette bands in ascending order; each begins after the previous one ends.
pub const MATERIAL_BANDS: [MaterialBand; 15] = [
    MaterialBand {
        last: 8,
        kind: MaterialType::Unphysical,
    },
    MaterialBand {
        last: 16,
        kind: MaterialType::Foliage,
    },
    MaterialBand {
        last: 24,
        kind: MaterialType::Glass,
    },
    MaterialBand {
        last: 32,
        kind: MaterialType::Ice,
    },
    MaterialBand {
        last: 48,
        kind: MaterialType::Plastic,
    },
    MaterialBand {
        last: 72,
        kind: MaterialType::Wood,
    },
    MaterialBand {
        last: 88,
        kind: MaterialType::Dirt,
    },
    MaterialBand {
        last: 112,
        kind: MaterialType::Plaster,
    },
    MaterialBand {
        last: 136,
        kind: MaterialType::Brick,
    },
    MaterialBand {
        last: 168,
        kind: MaterialType::Concrete,
    },
    MaterialBand {
        last: 184,
        kind: MaterialType::WeakMetal,
    },
    MaterialBand {
        last: 208,
        kind: MaterialType::HardMetal,
    },
    MaterialBand {
        last: 224,
        kind: MaterialType::HeavyMetal,
    },
    MaterialBand {
        last: 248,
        kind: MaterialType::Rock,
    },
    MaterialBand {
        last: 255,
        kind: MaterialType::Unbreakable,
    },
];

/// The material type of a palette id; 0 is [`MaterialType::Empty`].
pub fn material_type(id: u8) -> MaterialType {
    if id == 0 {
        return MaterialType::Empty;
    }
    MATERIAL_BANDS
        .iter()
        .find(|band| id <= band.last)
        .map_or(MaterialType::Unbreakable, |band| band.kind)
}

/// Whether an id is neither empty nor unphysical.
pub fn material_is_solid(id: u8) -> bool {
    !matches!(
        material_type(id),
        MaterialType::Empty | MaterialType::Unphysical
    )
}

/// The hardest class of material, which no hole removes.
pub const HARDNESS_UNBREAKABLE: u8 = 3;

/// How hard a material type is for a hole to remove, from 0 to
/// [`HARDNESS_UNBREAKABLE`]. A hole removes class 0 out to its soft radius,
/// class 1 out to its medium radius, class 2 out to its hard radius and
/// class 3 nowhere.
pub const fn material_hardness(kind: MaterialType) -> u8 {
    match kind {
        MaterialType::Foliage
        | MaterialType::Glass
        | MaterialType::Ice
        | MaterialType::Plastic
        | MaterialType::Wood
        | MaterialType::Dirt
        | MaterialType::Plaster => 0,
        MaterialType::Brick | MaterialType::Concrete | MaterialType::WeakMetal => 1,
        MaterialType::HardMetal => 2,
        MaterialType::Empty
        | MaterialType::Unphysical
        | MaterialType::HeavyMetal
        | MaterialType::Rock
        | MaterialType::Unbreakable => HARDNESS_UNBREAKABLE,
    }
}

/// A preset from the properties that vary between families; everything else
/// keeps the [`Material`] default.
#[allow(
    clippy::too_many_arguments,
    reason = "a preset names every property it sets, in table order"
)]
const fn preset(
    color: [f32; 3],
    density: f32,
    strength: f32,
    friction: f32,
    restitution: f32,
    rolling_resistance: f32,
    roughness: f32,
    metallic: f32,
    transmission: f32,
) -> Material {
    Material {
        color: Color {
            r: color[0],
            g: color[1],
            b: color[2],
        },
        density,
        strength,
        friction,
        restitution,
        rolling_resistance,
        emissive: 0.0,
        roughness,
        metallic,
        transmission,
    }
}

/// The default properties of a material type.
pub fn material_preset(kind: MaterialType) -> Material {
    let infinite = f32::INFINITY;
    match kind {
        MaterialType::Empty => Material::default(),
        MaterialType::Unphysical => preset(
            [0.70, 0.70, 0.72],
            0.0,
            infinite,
            0.0,
            0.0,
            0.0,
            1.0,
            0.0,
            0.0,
        ),
        MaterialType::Foliage => preset(
            [0.24, 0.42, 0.16],
            200.0,
            20.0e3,
            0.70,
            0.0,
            0.0,
            0.90,
            0.0,
            0.0,
        ),
        MaterialType::Glass => preset(
            [0.78, 0.86, 0.88],
            2500.0,
            40.0e3,
            0.35,
            0.15,
            0.0,
            0.05,
            0.0,
            0.75,
        ),
        MaterialType::Ice => preset(
            [0.72, 0.85, 0.92],
            900.0,
            60.0e3,
            0.08,
            0.05,
            0.0,
            0.20,
            0.0,
            0.0,
        ),
        MaterialType::Plastic => preset(
            [0.85, 0.32, 0.22],
            1000.0,
            120.0e3,
            0.45,
            0.25,
            0.0,
            0.40,
            0.0,
            0.0,
        ),
        MaterialType::Wood => preset(
            [0.52, 0.35, 0.18],
            600.0,
            250.0e3,
            0.60,
            0.10,
            0.0,
            0.80,
            0.0,
            0.0,
        ),
        MaterialType::Dirt => preset(
            [0.36, 0.27, 0.18],
            1500.0,
            150.0e3,
            0.85,
            0.0,
            0.02,
            1.0,
            0.0,
            0.0,
        ),
        MaterialType::Plaster => preset(
            [0.86, 0.84, 0.79],
            1200.0,
            200.0e3,
            0.70,
            0.0,
            0.0,
            0.95,
            0.0,
            0.0,
        ),
        MaterialType::Brick => preset(
            [0.55, 0.24, 0.18],
            1900.0,
            600.0e3,
            0.80,
            0.05,
            0.0,
            0.90,
            0.0,
            0.0,
        ),
        MaterialType::Concrete => preset(
            [0.62, 0.62, 0.60],
            2400.0,
            1.2e6,
            0.80,
            0.05,
            0.0,
            0.85,
            0.0,
            0.0,
        ),
        MaterialType::WeakMetal => preset(
            [0.56, 0.57, 0.58],
            7000.0,
            900.0e3,
            0.50,
            0.10,
            0.0,
            0.50,
            1.0,
            0.0,
        ),
        MaterialType::HardMetal => preset(
            [0.66, 0.67, 0.69],
            7800.0,
            4.0e6,
            0.45,
            0.15,
            0.0,
            0.35,
            1.0,
            0.0,
        ),
        MaterialType::HeavyMetal => preset(
            [0.44, 0.45, 0.47],
            7900.0,
            12.0e6,
            0.45,
            0.15,
            0.0,
            0.30,
            1.0,
            0.0,
        ),
        MaterialType::Rock => preset(
            [0.45, 0.44, 0.42],
            2700.0,
            2.0e6,
            0.85,
            0.05,
            0.0,
            0.95,
            0.0,
            0.0,
        ),
        MaterialType::Unbreakable => preset(
            [0.30, 0.30, 0.32],
            2400.0,
            infinite,
            0.80,
            0.05,
            0.0,
            0.90,
            0.0,
            0.0,
        ),
    }
}

/// The default properties of the type an id belongs to.
pub fn default_material(id: u8) -> Material {
    material_preset(material_type(id))
}

/// The lower-case display name of a material type.
pub const fn material_type_name(kind: MaterialType) -> &'static str {
    match kind {
        MaterialType::Empty => "empty",
        MaterialType::Unphysical => "unphysical",
        MaterialType::Foliage => "foliage",
        MaterialType::Glass => "glass",
        MaterialType::Ice => "ice",
        MaterialType::Plastic => "plastic",
        MaterialType::Wood => "wood",
        MaterialType::Dirt => "dirt",
        MaterialType::Plaster => "plaster",
        MaterialType::Brick => "brick",
        MaterialType::Concrete => "concrete",
        MaterialType::WeakMetal => "weak metal",
        MaterialType::HardMetal => "hard metal",
        MaterialType::HeavyMetal => "heavy metal",
        MaterialType::Rock => "rock",
        MaterialType::Unbreakable => "unbreakable",
    }
}

/// The first palette id of a type's band, or 0 when the type has no band.
pub fn material_band_first(kind: MaterialType) -> u8 {
    let mut first = 1_u8;
    for band in &MATERIAL_BANDS {
        if band.kind == kind {
            return first;
        }
        first = band.last.saturating_add(1);
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every id from 1 up belongs to a band, and the bands agree with the lookups.
    #[test]
    fn bands_cover_every_id() {
        assert_eq!(material_type(0), MaterialType::Empty);
        assert_eq!(MATERIAL_BANDS[MATERIAL_BANDS.len() - 1].last, 255);
        let mut previous = 0;
        for band in &MATERIAL_BANDS {
            assert!(band.last > previous);
            previous = band.last;
            assert_eq!(material_type(band.last), band.kind);
            let first = material_band_first(band.kind);
            assert_ne!(first, 0);
            assert_eq!(material_type(first), band.kind);
        }
        for id in 1..=255_u8 {
            assert_ne!(material_type(id), MaterialType::Empty);
        }
        assert_eq!(material_band_first(MaterialType::Unphysical), 1);
        assert_eq!(material_band_first(MaterialType::Foliage), 9);
        assert_eq!(material_band_first(MaterialType::Unbreakable), 249);
        assert_eq!(material_band_first(MaterialType::Empty), 0);
        assert_eq!(
            material_type(material_band_first(MaterialType::Glass)),
            MaterialType::Glass
        );
    }

    /// A default follows the preset of its band.
    #[test]
    fn defaults_follow_the_band() {
        for id in 0..=255_u8 {
            assert_eq!(default_material(id), material_preset(material_type(id)));
        }
    }

    /// Only empty and unphysical ids are not solid.
    #[test]
    fn solidity() {
        assert!(!material_is_solid(0));
        assert!(!material_is_solid(material_band_first(
            MaterialType::Unphysical
        )));
        assert!(material_is_solid(material_band_first(MaterialType::Wood)));
        assert!(material_is_solid(255));
        assert!(material_preset(MaterialType::Unphysical).density.abs() < 1e-6);
    }

    /// Hardness never falls from the soft materials to the unbreakable ones.
    #[test]
    fn hardness_classes() {
        assert_eq!(material_hardness(MaterialType::Wood), 0);
        assert_eq!(material_hardness(MaterialType::Plaster), 0);
        assert_eq!(material_hardness(MaterialType::Brick), 1);
        assert_eq!(material_hardness(MaterialType::Concrete), 1);
        assert_eq!(material_hardness(MaterialType::HardMetal), 2);
        assert_eq!(material_hardness(MaterialType::Rock), HARDNESS_UNBREAKABLE);
        assert_eq!(
            material_hardness(MaterialType::Unbreakable),
            HARDNESS_UNBREAKABLE
        );
    }

    /// Strength rises from foliage to heavy metal and the unbreakable never fails.
    #[test]
    fn strength_ordering() {
        let strength = |kind| material_preset(kind).strength;
        let order = [
            MaterialType::Foliage,
            MaterialType::Glass,
            MaterialType::Ice,
            MaterialType::Plastic,
            MaterialType::Wood,
            MaterialType::Brick,
            MaterialType::Concrete,
            MaterialType::Rock,
            MaterialType::HardMetal,
            MaterialType::HeavyMetal,
        ];
        for pair in order.windows(2) {
            assert!(strength(pair[0]) < strength(pair[1]));
        }
        assert!(strength(MaterialType::Unbreakable).is_infinite());
        assert!(strength(MaterialType::Unphysical).is_infinite());
        assert!((material_preset(MaterialType::HardMetal).metallic - 1.0).abs() < 1e-6);
        assert!(material_preset(MaterialType::Wood).metallic.abs() < 1e-6);
        assert!(
            material_preset(MaterialType::Glass).roughness
                < material_preset(MaterialType::Plaster).roughness
        );
        assert_eq!(MATERIAL_TYPE_COUNT, 16);
        assert_eq!(material_type_name(MaterialType::WeakMetal), "weak metal");
    }
}
