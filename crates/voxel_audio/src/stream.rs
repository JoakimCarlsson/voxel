//! Streamed audio: the decoder interface and the ring that carries decoded
//! frames from the control thread to the mixer.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};

use crate::clip::ClipInfo;

/// A source of decoded frames read in order, from a file or another decoder.
pub trait Stream: Send {
    /// The shape of the stream.
    fn info(&self) -> &ClipInfo;

    /// Decodes the next frames into `interleaved`, which holds whole frames, and
    /// returns how many frames were decoded; zero at the end.
    fn read(&mut self, interleaved: &mut [f32]) -> usize;

    /// Moves the read position, clamped to the stream.
    fn seek(&mut self, frame: i64);
}

/// One stereo frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StereoFrame {
    /// The left sample.
    pub left: f32,
    /// The right sample.
    pub right: f32,
}

/// A single-producer single-consumer ring of interleaved frames. The control
/// thread writes and the mixer reads, with no lock between them.
#[derive(Debug)]
pub struct StreamRing {
    /// Which ring of the world's pool this is.
    slot: usize,
    /// Sample storage as raw `f32` bits.
    data: Vec<AtomicU32>,
    /// Frames the ring has room for, plus the one slot kept empty.
    capacity: usize,
    /// Samples per frame.
    channels: u32,
    /// The index of the next frame to write.
    head: AtomicUsize,
    /// The index of the next frame to read.
    tail: AtomicUsize,
    /// Whether the decoder has reached its end.
    exhausted: AtomicBool,
    /// How many times the mixer found the ring empty.
    underruns: AtomicU64,
}

impl StreamRing {
    /// Creates an empty ring that holds `frames` frames of `channels` samples.
    pub fn new(slot: usize, channels: u32, frames: usize) -> Self {
        let channels = if channels == 0 { 1 } else { channels };
        let capacity = frames + 1;
        let data = (0..capacity * channels as usize)
            .map(|_| AtomicU32::new(0))
            .collect();
        Self {
            slot,
            data,
            capacity,
            channels,
            head: AtomicUsize::new(0),
            tail: AtomicUsize::new(0),
            exhausted: AtomicBool::new(false),
            underruns: AtomicU64::new(0),
        }
    }

    /// Which ring of the world's pool this is.
    pub fn slot(&self) -> usize {
        self.slot
    }

    /// Empties the ring and clears the exhausted flag.
    pub fn reset(&self) {
        self.head.store(0, Ordering::Relaxed);
        self.tail.store(0, Ordering::Relaxed);
        self.exhausted.store(false, Ordering::Release);
    }

    /// The frames that can be written now.
    pub fn writable_frames(&self) -> usize {
        if self.capacity == 0 {
            return 0;
        }
        let head = self.head.load(Ordering::Relaxed);
        let tail = self.tail.load(Ordering::Acquire);
        self.capacity - 1 - ((head + self.capacity - tail) % self.capacity)
    }

    /// The frames that can be read now.
    pub fn readable_frames(&self) -> usize {
        if self.capacity == 0 {
            return 0;
        }
        let head = self.head.load(Ordering::Acquire);
        let tail = self.tail.load(Ordering::Relaxed);
        (head + self.capacity - tail) % self.capacity
    }

    /// Appends whole frames; the caller keeps within [`Self::writable_frames`].
    pub fn write(&self, interleaved: &[f32]) {
        if self.capacity == 0 {
            return;
        }
        let channels = self.channels as usize;
        let mut head = self.head.load(Ordering::Relaxed);
        for frame in interleaved.chunks_exact(channels) {
            for (channel, sample) in frame.iter().enumerate() {
                if let Some(cell) = self.data.get(head * channels + channel) {
                    cell.store(sample.to_bits(), Ordering::Relaxed);
                }
            }
            head = (head + 1) % self.capacity;
        }
        self.head.store(head, Ordering::Release);
    }

    /// Removes the oldest frame as stereo; a mono frame is duplicated.
    pub fn read_frame(&self) -> Option<StereoFrame> {
        if self.capacity == 0 {
            return None;
        }
        let tail = self.tail.load(Ordering::Relaxed);
        if tail == self.head.load(Ordering::Acquire) {
            return None;
        }
        let channels = self.channels as usize;
        let sample = |channel: usize| {
            self.data
                .get(tail * channels + channel)
                .map_or(0.0, |cell| f32::from_bits(cell.load(Ordering::Relaxed)))
        };
        let left = sample(0);
        let right = if channels > 1 { sample(1) } else { left };
        self.tail
            .store((tail + 1) % self.capacity, Ordering::Release);
        Some(StereoFrame { left, right })
    }

    /// Marks whether the decoder has reached its end.
    pub fn set_exhausted(&self, exhausted: bool) {
        self.exhausted.store(exhausted, Ordering::Release);
    }

    /// Whether the decoder has reached its end.
    pub fn exhausted(&self) -> bool {
        self.exhausted.load(Ordering::Acquire)
    }

    /// Samples per frame.
    pub fn channels(&self) -> u32 {
        self.channels
    }

    /// Counts one more underrun.
    pub fn count_underrun(&self) {
        self.underruns.fetch_add(1, Ordering::Relaxed);
    }

    /// How many times the mixer found the ring empty.
    pub fn underruns(&self) -> u64 {
        self.underruns.load(Ordering::Relaxed)
    }
}
