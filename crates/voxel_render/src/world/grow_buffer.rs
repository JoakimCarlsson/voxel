//! A storage buffer that grows to fit what is written to it, up to the largest
//! size the device binds.

use crate::device::Gpu;

/// Smallest size of a buffer in bytes; a storage binding cannot be empty.
const MIN_BUFFER_BYTES: u64 = 256;

/// The largest size in bytes a storage buffer may have on a device whose
/// largest storage binding is `binding_limit` bytes and whose largest buffer is
/// `buffer_limit` bytes: the smaller of the two, rounded down to whole words,
/// and never under the smallest buffer.
pub const fn largest_capacity(binding_limit: u64, buffer_limit: u64) -> u64 {
    let smaller = if binding_limit < buffer_limit {
        binding_limit
    } else {
        buffer_limit
    };
    let words = smaller & !3;
    if words < MIN_BUFFER_BYTES {
        MIN_BUFFER_BYTES
    } else {
        words
    }
}

/// The largest size in bytes a storage buffer may have on `device`.
pub fn device_limit(device: &wgpu::Device) -> u64 {
    let limits = device.limits();
    largest_capacity(
        limits.max_storage_buffer_binding_size,
        limits.max_buffer_size,
    )
}

/// The bytes `bytes` of content take in a buffer: whole words, and at least the
/// smallest buffer.
const fn padded(bytes: u64) -> u64 {
    let words = bytes.saturating_add(3) & !3;
    if words < MIN_BUFFER_BYTES {
        MIN_BUFFER_BYTES
    } else {
        words
    }
}

/// The size in bytes of the buffer made to hold `bytes` of content where no
/// buffer may pass `limit`: the next power of two, or `limit` when that is
/// smaller. Content over `limit` does not fit the buffer this gives.
pub fn capacity_for(bytes: u64, limit: u64) -> u64 {
    padded(bytes)
        .checked_next_power_of_two()
        .map_or(limit, |capacity| capacity.min(limit))
}

/// A storage buffer that is replaced by a larger one when its contents outgrow
/// it, and that never grows past what the device binds. Content past that
/// limit is dropped, with one message for as long as it stays too large.
pub struct GrowBuffer {
    /// The buffer.
    buffer: wgpu::Buffer,
    /// Its size in bytes.
    capacity: u64,
    /// The largest size in bytes it may grow to.
    limit: u64,
    /// Whether the content last asked for was over the limit.
    over_limit: bool,
    /// What it is called.
    label: &'static str,
}

impl GrowBuffer {
    /// Creates a buffer of the smallest size.
    pub fn new(device: &wgpu::Device, label: &'static str) -> Self {
        Self {
            buffer: Self::allocate(device, label, MIN_BUFFER_BYTES),
            capacity: MIN_BUFFER_BYTES,
            limit: device_limit(device),
            over_limit: false,
            label,
        }
    }

    /// Allocates a storage buffer of `size` bytes.
    fn allocate(device: &wgpu::Device, label: &str, size: u64) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size,
            usage: wgpu::BufferUsages::STORAGE
                | wgpu::BufferUsages::COPY_DST
                | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        })
    }

    /// The current buffer.
    pub fn buffer(&self) -> &wgpu::Buffer {
        &self.buffer
    }

    /// The largest size in bytes the buffer may grow to.
    pub fn limit(&self) -> u64 {
        self.limit
    }

    /// The size of the buffer in bytes.
    pub fn capacity(&self) -> u64 {
        self.capacity
    }

    /// Remembers whether `bytes` of content pass the limit, and says so on the
    /// standard error the first time they do since they last fitted.
    fn note_demand(&mut self, bytes: u64) {
        let over = padded(bytes) > self.limit;
        if over && !self.over_limit {
            eprintln!(
                "voxel: the '{}' buffer needs {} bytes, over the {} bytes this GPU binds; what does not fit is not drawn",
                self.label,
                padded(bytes),
                self.limit
            );
        }
        self.over_limit = over;
    }

    /// Grows the buffer to hold `bytes`, or to the limit when they pass it,
    /// without writing anything. Returns whether it was replaced.
    pub fn reserve(&mut self, gpu: &Gpu, bytes: u64) -> bool {
        self.note_demand(bytes);
        let capacity = capacity_for(bytes, self.limit);
        if capacity <= self.capacity {
            return false;
        }
        self.capacity = capacity;
        self.buffer = Self::allocate(&gpu.device, self.label, self.capacity);
        true
    }

    /// Grows the buffer to hold `bytes`, or to the limit when they pass it,
    /// copying what it held into the new buffer on the GPU, so nothing has to
    /// be written again. Returns whether it was replaced.
    pub fn reserve_keeping(&mut self, gpu: &Gpu, bytes: u64) -> bool {
        let held = self.capacity;
        let old = self.buffer.clone();
        if !self.reserve(gpu, bytes) {
            return false;
        }
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("grow buffer"),
            });
        encoder.copy_buffer_to_buffer(&old, 0, &self.buffer, 0, held);
        gpu.queue.submit([encoder.finish()]);
        true
    }

    /// Whether `bytes` bytes at `offset` lie inside the buffer.
    pub fn holds(&self, offset: u64, bytes: u64) -> bool {
        offset
            .checked_add(bytes)
            .is_some_and(|end| end <= self.capacity)
    }

    /// Writes `bytes` at `offset` bytes into the buffer, which `reserve` must
    /// have made large enough. A write that would end past the buffer, as when
    /// the content passed the limit, is dropped whole.
    pub fn write_at(&self, gpu: &Gpu, offset: u64, bytes: &[u8]) {
        if self.holds(offset, bytes.len() as u64) && !bytes.is_empty() {
            gpu.queue.write_buffer(&self.buffer, offset, bytes);
        }
    }

    /// Writes `bytes` from the start, growing the buffer when they do not
    /// fit. Bytes past the limit are not written. Returns whether the buffer
    /// was replaced.
    pub fn write(&mut self, gpu: &Gpu, bytes: &[u8]) -> bool {
        let replaced = self.reserve(gpu, bytes.len() as u64);
        let kept = usize::try_from(self.capacity)
            .map_or(bytes.len(), |capacity| bytes.len().min(capacity));
        if kept > 0 {
            gpu.queue.write_buffer(&self.buffer, 0, &bytes[..kept]);
        }
        replaced
    }

    /// Writes `bytes` as [`GrowBuffer::write`] does, but only the part that
    /// differs from `sent`, what the buffer was last written with, when the
    /// buffer was not replaced and holds as many bytes as before. Both are
    /// compared in items of `unit` bytes, a multiple of four. Returns whether
    /// the buffer was replaced.
    pub fn write_changed(&mut self, gpu: &Gpu, bytes: &[u8], sent: &[u8], unit: usize) -> bool {
        let replaced = self.reserve(gpu, bytes.len() as u64);
        let kept = usize::try_from(self.capacity)
            .map_or(bytes.len(), |capacity| bytes.len().min(capacity));
        let range = if replaced || sent.len() != bytes.len() {
            0..kept
        } else {
            changed_range(&bytes[..kept], &sent[..kept], unit)
        };
        if !range.is_empty() {
            gpu.queue
                .write_buffer(&self.buffer, range.start as u64, &bytes[range]);
        }
        replaced
    }
}

/// The bytes of `bytes` from the first item of `unit` bytes that differs from
/// the item at its place in `sent` to the end of the last that does; empty
/// when none does. The two are as long as each other.
fn changed_range(bytes: &[u8], sent: &[u8], unit: usize) -> std::ops::Range<usize> {
    let differs = |(now, before): &(&[u8], &[u8])| now != before;
    let items = || bytes.chunks(unit).zip(sent.chunks(unit));
    let Some(first) = items().position(|pair| differs(&pair)) else {
        return 0..0;
    };
    let last = items().rposition(|pair| differs(&pair)).unwrap_or(first);
    first * unit..bytes.len().min((last + 1) * unit)
}

#[cfg(test)]
mod tests {
    //! The sizes a buffer grows to, and the part of it a write sends.

    use super::{MIN_BUFFER_BYTES, capacity_for, changed_range, largest_capacity};

    /// One gibibyte.
    const GIB: u64 = 1 << 30;

    /// Only the items from the first that changed to the last that changed
    /// are sent, and nothing when none did.
    #[test]
    fn only_the_changed_items_are_sent() {
        let sent: Vec<u8> = (0..32).collect();
        assert!(changed_range(&sent, &sent, 4).is_empty());
        let mut bytes = sent.clone();
        bytes[9] = 200;
        assert_eq!(changed_range(&bytes, &sent, 4), 8..12);
        bytes[22] = 200;
        assert_eq!(changed_range(&bytes, &sent, 4), 8..24);
        bytes[31] = 200;
        assert_eq!(changed_range(&bytes, &sent, 8), 8..32);
        assert_eq!(changed_range(&bytes[..30], &sent[..30], 8), 8..24);
    }

    /// The limit is the smaller device limit, rounded down to whole words.
    #[test]
    fn limit_is_the_smaller_limit_in_whole_words() {
        assert_eq!(largest_capacity(2 * GIB - 1, 4 * GIB), 2 * GIB - 4);
        assert_eq!(largest_capacity(2 * GIB - 4, 4 * GIB), 2 * GIB - 4);
        assert_eq!(largest_capacity(4 * GIB, GIB + 6), GIB + 4);
        assert_eq!(largest_capacity(u64::MAX, u64::MAX), u64::MAX - 3);
        assert_eq!(largest_capacity(0, GIB), MIN_BUFFER_BYTES);
    }

    /// Below the limit a buffer is the next power of two, never under the
    /// smallest buffer.
    #[test]
    fn capacity_is_the_next_power_of_two() {
        let limit = 2 * GIB - 4;
        assert_eq!(capacity_for(0, limit), MIN_BUFFER_BYTES);
        assert_eq!(capacity_for(257, limit), 512);
        assert_eq!(capacity_for(1024, limit), 1024);
        assert_eq!(capacity_for(GIB, limit), GIB);
    }

    /// Content between a gibibyte and the limit gets a buffer of the limit,
    /// where a power of two would pass it.
    #[test]
    fn capacity_is_clamped_to_the_limit() {
        let limit = 2 * GIB - 4;
        assert_eq!(capacity_for(GIB + 1, limit), limit);
        assert_eq!(capacity_for(limit, limit), limit);
        assert_eq!(capacity_for(limit + 1, limit), limit);
        assert_eq!(capacity_for(u64::MAX, limit), limit);
    }

    /// A buffer never shrinks under what its content takes while that fits.
    #[test]
    fn capacity_holds_content_within_the_limit() {
        let limit = 2 * GIB - 4;
        for bytes in [1, 255, 256, 4097, GIB - 1, GIB + 5, limit - 1, limit] {
            let capacity = capacity_for(bytes, limit);
            assert!(capacity >= bytes && capacity <= limit && capacity.is_multiple_of(4));
        }
    }
}
