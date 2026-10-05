//! The little-endian byte stream both sides of the document boundary read and
//! write: integers, floats, length-prefixed strings and identifiers.

use voxel_document::Guid;
use voxel_math::{Basis, Quat, Transform, Vec3};

/// Appends values to a byte vector.
#[derive(Default)]
pub(super) struct Writer {
    /// The bytes written so far.
    pub(super) bytes: Vec<u8>,
}

impl Writer {
    /// Appends a byte.
    pub(super) fn u8(&mut self, value: u8) {
        self.bytes.push(value);
    }

    /// Appends a boolean as one byte.
    pub(super) fn bool(&mut self, value: bool) {
        self.u8(u8::from(value));
    }

    /// Appends a `u32`.
    pub(super) fn u32(&mut self, value: u32) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    /// Appends an `i32`.
    pub(super) fn i32(&mut self, value: i32) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    /// Appends a `u64`.
    pub(super) fn u64(&mut self, value: u64) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    /// Appends an `i64`.
    pub(super) fn i64(&mut self, value: i64) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    /// Appends an `f32`.
    pub(super) fn f32(&mut self, value: f32) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    /// Appends an `f64`.
    pub(super) fn f64(&mut self, value: f64) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    /// Appends a length as a `u32`.
    pub(super) fn len(&mut self, length: usize) -> Result<(), String> {
        self.u32(u32::try_from(length).map_err(|_| "a length does not fit in 32 bits".to_owned())?);
        Ok(())
    }

    /// Appends a length-prefixed string.
    pub(super) fn str(&mut self, text: &str) -> Result<(), String> {
        self.len(text.len())?;
        self.bytes.extend_from_slice(text.as_bytes());
        Ok(())
    }

    /// Appends a length-prefixed run of bytes.
    pub(super) fn bytes(&mut self, content: &[u8]) -> Result<(), String> {
        self.len(content.len())?;
        self.bytes.extend_from_slice(content);
        Ok(())
    }

    /// Appends an identifier.
    pub(super) fn guid(&mut self, value: Guid) {
        self.u64(value.high);
        self.u64(value.low);
    }

    /// Appends a vector.
    pub(super) fn vec3(&mut self, value: Vec3) {
        for part in value.to_array() {
            self.f32(part);
        }
    }

    /// Appends a quaternion.
    pub(super) fn quat(&mut self, value: Quat) {
        for part in value.to_array() {
            self.f32(part);
        }
    }

    /// Appends a transform as its basis columns and its origin.
    pub(super) fn transform(&mut self, value: &Transform) {
        self.vec3(value.basis.x);
        self.vec3(value.basis.y);
        self.vec3(value.basis.z);
        self.vec3(value.origin);
    }
}

/// Reads values from a byte slice.
pub(super) struct Reader<'a> {
    /// The bytes being read.
    bytes: &'a [u8],
    /// The next byte to read.
    position: usize,
}

impl<'a> Reader<'a> {
    /// Starts reading at the first byte.
    pub(super) const fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, position: 0 }
    }

    /// Takes the next `count` bytes.
    fn take(&mut self, count: usize) -> Result<&'a [u8], String> {
        let end = self
            .position
            .checked_add(count)
            .ok_or_else(|| "document stream is truncated".to_owned())?;
        let taken = self
            .bytes
            .get(self.position..end)
            .ok_or_else(|| "document stream is truncated".to_owned())?;
        self.position = end;
        Ok(taken)
    }

    /// Takes the next `N` bytes as an array.
    fn array<const N: usize>(&mut self) -> Result<[u8; N], String> {
        self.take(N)?
            .try_into()
            .map_err(|_| "document stream is truncated".to_owned())
    }

    /// Whether every byte has been read.
    pub(super) const fn finished(&self) -> bool {
        self.position == self.bytes.len()
    }

    /// Reads a byte.
    pub(super) fn u8(&mut self) -> Result<u8, String> {
        Ok(self.array::<1>()?[0])
    }

    /// Reads a boolean.
    pub(super) fn bool(&mut self) -> Result<bool, String> {
        Ok(self.u8()? != 0)
    }

    /// Reads a `u32`.
    pub(super) fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.array()?))
    }

    /// Reads an `i32`.
    pub(super) fn i32(&mut self) -> Result<i32, String> {
        Ok(i32::from_le_bytes(self.array()?))
    }

    /// Reads a `u64`.
    pub(super) fn u64(&mut self) -> Result<u64, String> {
        Ok(u64::from_le_bytes(self.array()?))
    }

    /// Reads an `i64`.
    pub(super) fn i64(&mut self) -> Result<i64, String> {
        Ok(i64::from_le_bytes(self.array()?))
    }

    /// Reads an `f32`.
    pub(super) fn f32(&mut self) -> Result<f32, String> {
        Ok(f32::from_le_bytes(self.array()?))
    }

    /// Reads an `f64`.
    pub(super) fn f64(&mut self) -> Result<f64, String> {
        Ok(f64::from_le_bytes(self.array()?))
    }

    /// Reads an element count, refusing one the remaining bytes cannot hold.
    pub(super) fn count(&mut self) -> Result<usize, String> {
        let count = usize::try_from(self.u32()?).map_err(|_| "count is too large".to_owned())?;
        if count > self.bytes.len() - self.position {
            return Err("document stream is truncated".to_owned());
        }
        Ok(count)
    }

    /// Reads a length-prefixed run of bytes.
    pub(super) fn bytes(&mut self) -> Result<&'a [u8], String> {
        let length = self.count()?;
        self.take(length)
    }

    /// Reads a length-prefixed string.
    pub(super) fn str(&mut self) -> Result<String, String> {
        String::from_utf8(self.bytes()?.to_vec())
            .map_err(|_| "document stream holds invalid UTF-8".to_owned())
    }

    /// Reads an identifier.
    pub(super) fn guid(&mut self) -> Result<Guid, String> {
        Ok(Guid {
            high: self.u64()?,
            low: self.u64()?,
        })
    }

    /// Reads a vector.
    pub(super) fn vec3(&mut self) -> Result<Vec3, String> {
        Ok(Vec3::new(self.f32()?, self.f32()?, self.f32()?))
    }

    /// Reads a quaternion.
    pub(super) fn quat(&mut self) -> Result<Quat, String> {
        Ok(Quat::new(
            self.f32()?,
            self.f32()?,
            self.f32()?,
            self.f32()?,
        ))
    }

    /// Reads a transform.
    pub(super) fn transform(&mut self) -> Result<Transform, String> {
        Ok(Transform {
            basis: Basis::new(self.vec3()?, self.vec3()?, self.vec3()?),
            origin: self.vec3()?,
        })
    }
}
