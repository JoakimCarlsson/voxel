//! The PNG encoder: RGBA8 pixels in, file bytes out.

use std::fmt;

/// The eight bytes every PNG file starts with.
const SIGNATURE: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];
/// Largest payload of one stored deflate block.
const STORED_BLOCK_LIMIT: usize = 65535;
/// Modulus of the Adler-32 checksum.
const ADLER_MODULUS: u32 = 65521;
/// The reflected CRC-32 polynomial.
const CRC_POLYNOMIAL: u32 = 0xEDB8_8320;
/// Bytes of one RGBA8 pixel.
const BYTES_PER_PIXEL: usize = 4;

/// Why an image cannot be encoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PngError {
    /// The width or height is zero, or there are no pixels.
    Empty,
    /// There are fewer pixel bytes than the dimensions need.
    Short,
}

impl fmt::Display for PngError {
    /// Writes the description of the failure.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Empty => "an image needs a size and pixels",
            Self::Short => "the image has fewer pixels than its size says",
        })
    }
}

impl std::error::Error for PngError {}

/// The 256-entry CRC-32 lookup table.
const fn crc_table() -> [u32; 256] {
    let mut table = [0_u32; 256];
    let mut index = 0;
    while index < 256 {
        let mut value = index as u32;
        let mut bit = 0;
        while bit < 8 {
            value = if value & 1 != 0 {
                CRC_POLYNOMIAL ^ (value >> 1)
            } else {
                value >> 1
            };
            bit += 1;
        }
        table[index] = value;
        index += 1;
    }
    table
}

/// The CRC-32 lookup table.
static CRC_TABLE: [u32; 256] = crc_table();

/// Appends a 32-bit value in big-endian order.
fn push_be32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_be_bytes());
}

/// Computes the CRC-32 of bytes.
fn crc32_of(bytes: &[u8]) -> u32 {
    let mut value = 0xFFFF_FFFF_u32;
    for &byte in bytes {
        let slot = usize::from(u8::try_from((value ^ u32::from(byte)) & 0xFF).unwrap_or(0));
        value = CRC_TABLE.get(slot).copied().unwrap_or(0) ^ (value >> 8);
    }
    value ^ 0xFFFF_FFFF
}

/// Computes the Adler-32 checksum of bytes.
fn adler32_of(bytes: &[u8]) -> u32 {
    let mut low = 1_u32;
    let mut high = 0_u32;
    for &byte in bytes {
        low = (low + u32::from(byte)) % ADLER_MODULUS;
        high = (high + low) % ADLER_MODULUS;
    }
    (high << 16) | low
}

/// Appends a PNG chunk with its length and CRC.
fn push_chunk(out: &mut Vec<u8>, name: &[u8; 4], content: &[u8]) {
    push_be32(out, u32::try_from(content.len()).unwrap_or(u32::MAX));
    let start = out.len();
    out.extend_from_slice(name);
    out.extend_from_slice(content);
    let checksum = crc32_of(out.get(start..).unwrap_or_default());
    push_be32(out, checksum);
}

/// Wraps bytes in a zlib stream of uncompressed deflate blocks.
fn deflate_stored(raw: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    let mut at = 0;
    loop {
        let size = STORED_BLOCK_LIMIT.min(raw.len() - at);
        let last = at + size >= raw.len();
        let length = u16::try_from(size).unwrap_or(u16::MAX);
        out.push(u8::from(last));
        out.extend_from_slice(&length.to_le_bytes());
        out.extend_from_slice(&(!length).to_le_bytes());
        out.extend_from_slice(raw.get(at..at + size).unwrap_or_default());
        at += size;
        if at >= raw.len() {
            break;
        }
    }
    push_be32(&mut out, adler32_of(raw));
    out
}

/// Encodes RGBA8 pixels, top row first, as a PNG file.
///
/// # Errors
///
/// [`PngError::Empty`] when the width, the height or the pixels are empty, and
/// [`PngError::Short`] when there are fewer pixel bytes than the dimensions
/// need. Bytes beyond the dimensions are ignored.
pub fn encode_png(width: u32, height: u32, pixels: &[u8]) -> Result<Vec<u8>, PngError> {
    if width == 0 || height == 0 || pixels.is_empty() {
        return Err(PngError::Empty);
    }
    let stride = usize::try_from(width)
        .ok()
        .and_then(|columns| columns.checked_mul(BYTES_PER_PIXEL))
        .ok_or(PngError::Short)?;
    let rows = usize::try_from(height).map_err(|_| PngError::Short)?;
    let needed = stride.checked_mul(rows).ok_or(PngError::Short)?;
    if pixels.len() < needed {
        return Err(PngError::Short);
    }

    let mut raw = Vec::with_capacity(needed + rows);
    for line in pixels.chunks_exact(stride).take(rows) {
        raw.push(0);
        raw.extend_from_slice(line);
    }

    let mut header = Vec::with_capacity(13);
    push_be32(&mut header, width);
    push_be32(&mut header, height);
    header.extend_from_slice(&[8, 6, 0, 0, 0]);

    let mut out = SIGNATURE.to_vec();
    push_chunk(&mut out, b"IHDR", &header);
    push_chunk(&mut out, b"IDAT", &deflate_stored(&raw));
    push_chunk(&mut out, b"IEND", &[]);
    Ok(out)
}
