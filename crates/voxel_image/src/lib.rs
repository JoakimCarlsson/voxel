//! Pixel images and their file encodings.
//!
//! Owns the PNG writer: an RGBA8 image becomes a PNG file whose pixel data is
//! stored in uncompressed deflate blocks, so encoding is exact, fast and needs
//! no dependency.
//!
//! Nothing here knows a window, a device or an engine object.
//!
//! Modules:
//!
//! - `png`: the checksums, the chunk framing and the encoder

mod png;

pub use png::{PngError, encode_png};
