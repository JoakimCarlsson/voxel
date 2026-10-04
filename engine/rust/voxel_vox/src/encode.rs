//! The flat byte form of a [`Model`] that the C++ side decodes.
//!
//! Every integer and float is little-endian. The layout is:
//!
//! 1. `u32` colour count, then three `f32` linear channels per colour.
//! 2. `u32` patch count, then per patch a `u32` index, a `u32` mask of the
//!    present fields (bit 0 metallic, 1 roughness, 2 transmission, 3 emissive)
//!    and four `f32` values in that order, zero when absent.
//! 3. `u32` object count, then per object a length-prefixed name, three `u32`
//!    dimensions and the cells.
//! 4. `u32` placement count, then per placement a length-prefixed name, twelve
//!    `f32` (basis columns x, y, z, then the origin), an `i32` parent and an
//!    `i32` object.

use crate::error::Error;
use crate::math::Vec3;
use crate::model::{MaterialFields, Model};

/// Mask bit of the metallic field.
const METALLIC: u32 = 1;
/// Mask bit of the roughness field.
const ROUGHNESS: u32 = 1 << 1;
/// Mask bit of the transmission field.
const TRANSMISSION: u32 = 1 << 2;
/// Mask bit of the emissive field.
const EMISSIVE: u32 = 1 << 3;

/// Appends a little-endian `u32`.
fn put_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

/// Appends a little-endian `i32`.
fn put_i32(out: &mut Vec<u8>, value: i32) {
    out.extend_from_slice(&value.to_le_bytes());
}

/// Appends a little-endian `f32`.
fn put_f32(out: &mut Vec<u8>, value: f32) {
    out.extend_from_slice(&value.to_le_bytes());
}

/// Appends a length as a `u32`.
fn put_len(out: &mut Vec<u8>, length: usize) -> Result<(), Error> {
    put_u32(
        out,
        u32::try_from(length).map_err(|_| Error::OutputTooLarge)?,
    );
    Ok(())
}

/// Appends a length-prefixed byte string.
fn put_bytes(out: &mut Vec<u8>, bytes: &[u8]) -> Result<(), Error> {
    put_len(out, bytes.len())?;
    out.extend_from_slice(bytes);
    Ok(())
}

/// Appends a vector as three `f32`.
fn put_vec3(out: &mut Vec<u8>, vector: Vec3) {
    put_f32(out, vector.x);
    put_f32(out, vector.y);
    put_f32(out, vector.z);
}

/// Appends the mask and values of a material patch.
fn put_fields(out: &mut Vec<u8>, fields: &MaterialFields) {
    let slots = [
        (METALLIC, fields.metallic),
        (ROUGHNESS, fields.roughness),
        (TRANSMISSION, fields.transmission),
        (EMISSIVE, fields.emissive),
    ];
    let mask = slots
        .iter()
        .filter(|(_, value)| value.is_some())
        .fold(0, |mask, (bit, _)| mask | bit);
    put_u32(out, mask);
    for (_, value) in slots {
        put_f32(out, value.unwrap_or_default());
    }
}

/// Encodes a model into the layout described in the module documentation.
///
/// # Errors
///
/// Fails when a count or length does not fit in a `u32`.
pub(crate) fn encode(model: &Model) -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    put_len(&mut out, model.colors.len())?;
    for color in &model.colors {
        for channel in color {
            put_f32(&mut out, *channel);
        }
    }
    put_len(&mut out, model.patches.len())?;
    for patch in &model.patches {
        put_u32(&mut out, u32::from(patch.index));
        put_fields(&mut out, &patch.fields);
    }
    put_len(&mut out, model.objects.len())?;
    for object in &model.objects {
        put_bytes(&mut out, &object.name)?;
        put_u32(&mut out, object.dims.x);
        put_u32(&mut out, object.dims.y);
        put_u32(&mut out, object.dims.z);
        out.extend_from_slice(&object.cells);
    }
    put_len(&mut out, model.placements.len())?;
    for placement in &model.placements {
        put_bytes(&mut out, &placement.name)?;
        let transform = &placement.transform;
        put_vec3(&mut out, transform.basis.x);
        put_vec3(&mut out, transform.basis.y);
        put_vec3(&mut out, transform.basis.z);
        put_vec3(&mut out, transform.origin);
        put_i32(&mut out, placement.parent);
        put_i32(&mut out, placement.object);
    }
    Ok(out)
}
