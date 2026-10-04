//! Rotations, translations and the change from vox axes (Z up, voxels) to
//! engine axes (Y up, meters).

use crate::error::Error;
use crate::math::{Basis, Transform, Vec3};
use crate::model::Dims;
use crate::number;

/// The packed rotation byte that encodes the identity.
pub(crate) const IDENTITY_ROTATION_BYTE: u8 = 4;

/// The edge of one voxel in meters.
pub(crate) const VOXEL_SIZE_METERS: f32 = 0.1;

/// Decodes a packed rotation byte into a signed permutation basis.
pub(crate) fn rotation_from_byte(packed: u8) -> Result<Basis, Error> {
    let first = usize::from(packed & 0x3);
    let second = usize::from((packed >> 2) & 0x3);
    if first > 2 || second > 2 || first == second {
        return Err(Error::InvalidRotation);
    }
    let columns = [first, second, 3 - first - second];
    let signs = [0x10_u8, 0x20, 0x40].map(|bit| if packed & bit != 0 { -1.0 } else { 1.0 });
    let mut rows = [[0.0_f32; 3]; 3];
    for ((row, column), sign) in rows.iter_mut().zip(columns).zip(signs) {
        if let Some(cell) = row.get_mut(column) {
            *cell = sign;
        }
    }
    let [r0, r1, r2] = rows;
    Ok(Basis::new(
        Vec3::new(r0[0], r1[0], r2[0]),
        Vec3::new(r0[1], r1[1], r2[1]),
        Vec3::new(r0[2], r1[2], r2[2]),
    ))
}

/// Parses the `_r` attribute, an unsigned integer truncated to one byte.
pub(crate) fn parse_rotation_byte(text: &[u8]) -> Result<u8, Error> {
    let value = number::parse_unsigned(text)?;
    Ok(value.to_le_bytes()[0])
}

/// Parses a translation of three space-separated integers; empty fields are
/// skipped and fields past the third are ignored.
pub(crate) fn parse_translation(text: &[u8]) -> Result<Vec3, Error> {
    let mut fields = text
        .split(|&byte| byte == b' ')
        .filter(|field| !field.is_empty());
    let mut next = || -> Result<f32, Error> {
        let field = fields.next().ok_or(Error::InvalidTranslation)?;
        number::parse_signed(field).map(|value| value as f32)
    };
    let x = next()?;
    let y = next()?;
    let z = next()?;
    Ok(Vec3::new(x, y, z))
}

/// The change of basis from vox axes to engine axes.
fn vox_to_engine() -> Basis {
    Basis::new(
        Vec3::new(1.0, 0.0, 0.0),
        Vec3::new(0.0, 0.0, -1.0),
        Vec3::new(0.0, 1.0, 0.0),
    )
}

/// Converts a vox pose into an engine transform in meters. A shape's origin is
/// moved from its centre pivot to its corner; a group (`dims` is `None`) is
/// not.
pub(crate) fn placement_transform(
    rotation: &Basis,
    translation: Vec3,
    dims: Option<Dims>,
) -> Transform {
    let change = vox_to_engine();
    let basis = change.compose(rotation).compose(&change.transposed());
    let origin = match dims {
        None => change.apply(translation) * VOXEL_SIZE_METERS,
        Some(dims) => {
            let pivot = Vec3::new(
                (dims.x / 2) as f32,
                (dims.y / 2) as f32,
                (dims.z / 2) as f32,
            );
            let anchor = Vec3::new(0.0, 0.0, dims.y as f32) + change.apply(pivot);
            (change.apply(translation) - basis.apply(anchor)) * VOXEL_SIZE_METERS
        }
    };
    Transform { basis, origin }
}
