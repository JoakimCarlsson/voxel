//! A storage buffer that grows to fit what is written to it.

use crate::device::Gpu;

/// Smallest size of a buffer in bytes; a storage binding cannot be empty.
const MIN_BUFFER_BYTES: u64 = 256;

/// A storage buffer that is replaced by a larger one when its contents outgrow it.
pub struct GrowBuffer {
    /// The buffer.
    buffer: wgpu::Buffer,
    /// Its size in bytes.
    capacity: u64,
    /// What it is called.
    label: &'static str,
}

impl GrowBuffer {
    /// Creates a buffer of the smallest size.
    pub fn new(device: &wgpu::Device, label: &'static str) -> Self {
        Self {
            buffer: Self::allocate(device, label, MIN_BUFFER_BYTES),
            capacity: MIN_BUFFER_BYTES,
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

    /// Grows the buffer to hold `bytes` without writing anything. Returns whether it was replaced.
    pub fn reserve(&mut self, gpu: &Gpu, bytes: u64) -> bool {
        let needed = bytes.next_multiple_of(4).max(MIN_BUFFER_BYTES);
        if needed <= self.capacity {
            return false;
        }
        self.capacity = needed.next_power_of_two();
        self.buffer = Self::allocate(&gpu.device, self.label, self.capacity);
        true
    }

    /// Grows the buffer to hold `bytes`, copying what it held into the new
    /// buffer on the GPU, so nothing has to be written again. Returns whether
    /// it was replaced.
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

    /// Writes `bytes` at `offset` bytes into the buffer, which `reserve` must have made large enough.
    pub fn write_at(&self, gpu: &Gpu, offset: u64, bytes: &[u8]) {
        if !bytes.is_empty() {
            gpu.queue.write_buffer(&self.buffer, offset, bytes);
        }
    }

    /// Writes `bytes` from the start, growing the buffer when they do not
    /// fit. Returns whether the buffer was replaced.
    pub fn write(&mut self, gpu: &Gpu, bytes: &[u8]) -> bool {
        let needed = (bytes.len() as u64)
            .next_multiple_of(4)
            .max(MIN_BUFFER_BYTES);
        let replaced = needed > self.capacity;
        if replaced {
            self.capacity = needed.next_power_of_two();
            self.buffer = Self::allocate(&gpu.device, self.label, self.capacity);
        }
        if !bytes.is_empty() {
            gpu.queue.write_buffer(&self.buffer, 0, bytes);
        }
        replaced
    }
}
