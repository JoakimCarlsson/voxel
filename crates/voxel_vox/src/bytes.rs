//! A bounds-checked little-endian reader over a byte slice, and the chunk
//! dictionaries it reads.

use crate::error::Error;

/// Ordered key and value byte strings, as stored in chunks.
#[derive(Default)]
pub(crate) struct Dict {
    /// The entries in file order.
    entries: Vec<(Vec<u8>, Vec<u8>)>,
}

impl Dict {
    /// Finds the value of the first entry with `key`.
    pub(crate) fn get(&self, key: &str) -> Option<&[u8]> {
        self.entries
            .iter()
            .find(|(name, _)| name.as_slice() == key.as_bytes())
            .map(|(_, value)| value.as_slice())
    }
}

/// A cursor over bytes that fails instead of reading past the end.
pub(crate) struct Reader<'a> {
    /// The data being read.
    bytes: &'a [u8],
    /// The offset of the next unread byte.
    offset: usize,
}

impl<'a> Reader<'a> {
    /// Creates a reader at the start of `bytes`.
    pub(crate) fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, offset: 0 }
    }

    /// The number of unread bytes.
    pub(crate) fn remaining(&self) -> usize {
        self.bytes.len().saturating_sub(self.offset)
    }

    /// Consumes `count` bytes and returns them.
    pub(crate) fn take(&mut self, count: usize) -> Result<&'a [u8], Error> {
        let end = self.offset.checked_add(count).ok_or(Error::Truncated)?;
        let taken = self.bytes.get(self.offset..end).ok_or(Error::Truncated)?;
        self.offset = end;
        Ok(taken)
    }

    /// Consumes `count` bytes without looking at them.
    pub(crate) fn skip(&mut self, count: usize) -> Result<(), Error> {
        self.take(count).map(|_| ())
    }

    /// Reads one byte.
    pub(crate) fn u8(&mut self) -> Result<u8, Error> {
        let [byte] = *self.array::<1>()?;
        Ok(byte)
    }

    /// Reads a little-endian `u32`.
    pub(crate) fn u32(&mut self) -> Result<u32, Error> {
        self.array::<4>().map(|bytes| u32::from_le_bytes(*bytes))
    }

    /// Reads a little-endian `u32` as a byte count or length.
    pub(crate) fn length(&mut self) -> Result<usize, Error> {
        usize::try_from(self.u32()?).map_err(|_| Error::Truncated)
    }

    /// Reads a little-endian `i32`.
    pub(crate) fn i32(&mut self) -> Result<i32, Error> {
        self.array::<4>().map(|bytes| i32::from_le_bytes(*bytes))
    }

    /// Reads a length-prefixed byte string.
    pub(crate) fn text(&mut self) -> Result<Vec<u8>, Error> {
        let length = self.length()?;
        Ok(self.take(length)?.to_vec())
    }

    /// Reads a count-prefixed dictionary of byte strings.
    pub(crate) fn dict(&mut self) -> Result<Dict, Error> {
        let count = self.u32()?;
        let mut entries = Vec::new();
        for _ in 0..count {
            let key = self.text()?;
            let value = self.text()?;
            entries.push((key, value));
        }
        Ok(Dict { entries })
    }

    /// Consumes `N` bytes and returns them as an array.
    fn array<const N: usize>(&mut self) -> Result<&'a [u8; N], Error> {
        self.take(N)?.try_into().map_err(|_| Error::Truncated)
    }
}
