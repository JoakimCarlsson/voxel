//! The palette of a `.vox` file: colours from `RGBA` chunks and material
//! properties from `MATL` chunks.

use crate::bytes::{Dict, Reader};
use crate::error::Error;
use crate::model::{MaterialFields, MaterialPatch};
use crate::number;

/// The number of palette entries.
const PALETTE_SIZE: usize = 256;

/// Converts an 8-bit sRGB channel to a linear value.
fn srgb_to_linear(channel: u8) -> f32 {
    let value = f32::from(channel) / 255.0;
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

/// Reads an `RGBA` chunk into the colours of palette entries 1 and up,
/// replacing the entries it covers; the alpha channel is ignored.
pub(crate) fn read_colors(content: &mut Reader, colors: &mut Vec<[f32; 3]>) -> Result<(), Error> {
    let mut entry = 0;
    while entry + 1 < PALETTE_SIZE && content.remaining() >= 4 {
        let red = content.u8()?;
        let green = content.u8()?;
        let blue = content.u8()?;
        content.u8()?;
        let color = [
            srgb_to_linear(red),
            srgb_to_linear(green),
            srgb_to_linear(blue),
        ];
        match colors.get_mut(entry) {
            Some(slot) => *slot = color,
            None => colors.push(color),
        }
        entry += 1;
    }
    Ok(())
}

/// Parses an optional numeric property of a material.
fn optional_number(properties: &Dict, key: &str) -> Result<Option<f32>, Error> {
    properties.get(key).map(number::parse_float).transpose()
}

/// Clamps a value to `[0, 1]`.
fn unit(value: f32) -> f32 {
    value.clamp(0.0, 1.0)
}

/// Turns a `MATL` chunk into the change it makes to a palette entry. Metal,
/// glass and emissive types are recognised; an id outside the palette or a
/// type without a recognised name changes nothing.
pub(crate) fn material_patch(id: i32, properties: &Dict) -> Result<Option<MaterialPatch>, Error> {
    let Some(index) = usize::try_from(id)
        .ok()
        .filter(|&index| index < PALETTE_SIZE)
        .and_then(|index| u8::try_from(index).ok())
    else {
        return Ok(None);
    };
    let Some(kind) = properties.get("_type") else {
        return Ok(None);
    };
    let fields = match kind {
        b"_metal" => MaterialFields {
            metallic: Some(1.0),
            roughness: optional_number(properties, "_rough")?.map(unit),
            ..MaterialFields::default()
        },
        b"_glass" => {
            let roughness = optional_number(properties, "_rough")?.map(unit);
            let transmission = optional_number(properties, "_trans")?
                .map_or(0.75, |transparent| 1.0 - unit(transparent));
            MaterialFields {
                metallic: Some(0.0),
                roughness,
                transmission: Some(transmission),
                ..MaterialFields::default()
            }
        }
        b"_emit" => {
            let flux = optional_number(properties, "_flux")?;
            MaterialFields {
                emissive: Some(flux.map_or(1.0, |flux| if flux < 0.0 { 0.0 } else { flux })),
                ..MaterialFields::default()
            }
        }
        _ => return Ok(None),
    };
    Ok(Some(MaterialPatch { index, fields }))
}
