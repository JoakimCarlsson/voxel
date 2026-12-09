//! GPU zones and ray counters for a profile.
//!
//! For a frame the caller asks to profile, the renderer writes a timestamp
//! around every pass and counts the shadow and occlusion rays the visibility
//! pass traces. Both are copied into a buffer that is read a frame or two
//! later, without waiting for the GPU, and kept as a [`GpuProfile`] until the
//! caller takes it.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::device::Gpu;

/// Frames whose results may be waiting to be read at once.
const SLOTS: usize = 3;

/// Timestamps one frame records at most: two for each zone and one for the start.
const MAX_QUERIES: u32 = 128;

/// Bytes of the resolved timestamps.
const TIMESTAMP_BYTES: u64 = MAX_QUERIES as u64 * 8;

/// Words of the ray counters: shadow rays, shadow steps (two words), occlusion
/// rays and occlusion steps (two words).
const RAY_WORDS: usize = 6;

/// Bytes of the ray counters.
pub const RAY_BYTES: u64 = RAY_WORDS as u64 * 4;

/// Nanoseconds in a millisecond.
const NANOSECONDS_PER_MILLISECOND: f64 = 1.0e6;

/// A GPU zone of a profiled frame, timed from the frame's first timestamp.
#[derive(Clone, Debug, PartialEq)]
pub struct GpuZone {
    /// The pass, named as the renderer names its GPU zones.
    pub name: &'static str,
    /// The index in the frame's zones of the enclosing zone; none at the top.
    pub parent: Option<usize>,
    /// Milliseconds from the frame's first timestamp to the zone's start.
    pub begin_ms: f64,
    /// Milliseconds the zone lasted.
    pub duration_ms: f64,
}

/// A named value a profiled frame measured.
#[derive(Clone, Debug, PartialEq)]
pub struct GpuCounter {
    /// The counter's name, such as `gpu/shadow rays`.
    pub name: &'static str,
    /// Its value.
    pub value: f64,
}

/// The GPU zones and counters of one profiled frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GpuProfile {
    /// The frame number the caller gave when it asked for the profile.
    pub frame: u64,
    /// The zones, each after its parent.
    pub zones: Vec<GpuZone>,
    /// The ray counters.
    pub counters: Vec<GpuCounter>,
}

/// A zone as the timestamps that bound it.
#[derive(Clone, Copy, Debug)]
struct Span {
    /// The zone's name.
    name: &'static str,
    /// The index in the list of the enclosing zone.
    parent: Option<usize>,
    /// The timestamp where it began.
    begin: u32,
    /// The timestamp where it ended.
    end: u32,
}

/// Records zones into a command encoder while a profile is being recorded, and
/// does nothing otherwise.
pub struct ZoneRecorder {
    /// The queries timestamps are written to, when this frame is timed.
    queries: Option<wgpu::QuerySet>,
    /// The zones so far.
    spans: Vec<Span>,
    /// The open zones, innermost last; `None` for one past the query budget.
    open: Vec<Option<usize>>,
    /// The next timestamp to write.
    next: u32,
}

impl ZoneRecorder {
    /// A recorder that records nothing.
    pub fn disabled() -> Self {
        Self {
            queries: None,
            spans: Vec::new(),
            open: Vec::new(),
            next: 0,
        }
    }

    /// A recorder writing to `queries`, with the frame's first timestamp.
    fn timed(queries: &wgpu::QuerySet, encoder: &mut wgpu::CommandEncoder) -> Self {
        encoder.write_timestamp(queries, 0);
        Self {
            queries: Some(queries.clone()),
            spans: Vec::new(),
            open: Vec::new(),
            next: 1,
        }
    }

    /// Opens a zone named `name` inside the innermost open one.
    pub fn begin(&mut self, encoder: &mut wgpu::CommandEncoder, name: &'static str) {
        let Some(queries) = &self.queries else {
            return;
        };
        if self.next + 2 > MAX_QUERIES {
            self.open.push(None);
            return;
        }
        let parent = self.open.iter().rev().find_map(|zone| *zone);
        encoder.write_timestamp(queries, self.next);
        self.open.push(Some(self.spans.len()));
        self.spans.push(Span {
            name,
            parent,
            begin: self.next,
            end: self.next,
        });
        self.next += 1;
    }

    /// Closes the innermost open zone.
    pub fn end(&mut self, encoder: &mut wgpu::CommandEncoder) {
        let Some(queries) = &self.queries else {
            return;
        };
        if let Some(Some(index)) = self.open.pop() {
            encoder.write_timestamp(queries, self.next);
            self.spans[index].end = self.next;
            self.next += 1;
        }
    }

    /// Runs `body` inside a zone named `name`.
    pub fn zone<R>(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        name: &'static str,
        body: impl FnOnce(&mut wgpu::CommandEncoder, &mut Self) -> R,
    ) -> R {
        self.begin(encoder, name);
        let result = body(encoder, self);
        self.end(encoder);
        result
    }
}

/// A frame whose results are on their way back.
struct Pending {
    /// The profile's frame number.
    frame: u64,
    /// The zones, as timestamp indices.
    spans: Vec<Span>,
    /// Timestamps written.
    queries: u32,
    /// Set when the readback is mapped.
    ready: Arc<AtomicBool>,
}

/// One buffer results are read from, and what it holds.
struct Slot {
    /// The timestamps, then the ray counters.
    readback: wgpu::Buffer,
    /// The frame it holds, once copied.
    pending: Option<Pending>,
}

/// The queries, counters and readbacks of the profile.
pub struct Timings {
    /// The timestamp queries, when the device has them.
    queries: Option<wgpu::QuerySet>,
    /// Where the queries are resolved.
    resolve: wgpu::Buffer,
    /// The ray counters the visibility pass adds to.
    pub ray_stats: wgpu::Buffer,
    /// The readback buffers.
    slots: Vec<Slot>,
    /// Nanoseconds a timestamp tick lasts.
    period: f64,
    /// The slot the frame being recorded will copy into.
    claimed: Option<usize>,
    /// Profiles read back and not yet taken.
    ready: Vec<GpuProfile>,
}

impl Timings {
    /// Creates the buffers, and the queries when the device can write timestamps.
    pub fn new(gpu: &Gpu) -> Self {
        let device = &gpu.device;
        let queries = gpu.has_timestamps().then(|| {
            device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("gpu zones"),
                ty: wgpu::QueryType::Timestamp,
                count: MAX_QUERIES,
            })
        });
        let resolve = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("gpu zone timestamps"),
            size: TIMESTAMP_BYTES,
            usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let ray_stats = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ray statistics"),
            size: RAY_BYTES,
            usage: wgpu::BufferUsages::STORAGE
                | wgpu::BufferUsages::COPY_SRC
                | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let slots = (0..SLOTS)
            .map(|_| Slot {
                readback: device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("profile readback"),
                    size: TIMESTAMP_BYTES + RAY_BYTES,
                    usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                    mapped_at_creation: false,
                }),
                pending: None,
            })
            .collect();
        Self {
            queries,
            resolve,
            ray_stats,
            slots,
            period: f64::from(gpu.queue.get_timestamp_period()),
            claimed: None,
            ready: Vec::new(),
        }
    }

    /// Takes the profiles read back so far, oldest first.
    pub fn take(&mut self) -> Vec<GpuProfile> {
        std::mem::take(&mut self.ready)
    }

    /// Starts a profiled frame: claims a readback slot and zeroes the
    /// counters. Results that have come back are delivered first, and only
    /// when every slot still waits for its frame is the oldest waited for, so
    /// a frame may be recorded while the one before is on the GPU. Returns
    /// the recorder of zones for the frame.
    pub fn begin(&mut self, gpu: &Gpu, encoder: &mut wgpu::CommandEncoder) -> ZoneRecorder {
        if self.claimed.is_none() {
            self.collect(gpu, false);
            if self.slots.iter().all(|slot| slot.pending.is_some()) {
                self.collect(gpu, true);
            }
            self.claimed = self.slots.iter().position(|slot| slot.pending.is_none());
        }
        encoder.clear_buffer(&self.ray_stats, 0, None);
        match &self.queries {
            Some(queries) => ZoneRecorder::timed(queries, encoder),
            None => ZoneRecorder::disabled(),
        }
    }

    /// Ends a profiled frame: resolves its timestamps and copies them and the
    /// counters into the claimed slot. `zones` is what the frame recorded.
    pub fn finish(&mut self, encoder: &mut wgpu::CommandEncoder, zones: ZoneRecorder, frame: u64) {
        let Some(index) = self.claimed else {
            return;
        };
        let readback = &self.slots[index].readback;
        if let Some(queries) = &self.queries {
            encoder.resolve_query_set(queries, 0..zones.next, &self.resolve, 0);
            encoder.copy_buffer_to_buffer(&self.resolve, 0, readback, 0, u64::from(zones.next) * 8);
        }
        encoder.copy_buffer_to_buffer(&self.ray_stats, 0, readback, TIMESTAMP_BYTES, RAY_BYTES);
        self.slots[index].pending = Some(Pending {
            frame,
            spans: zones.spans,
            queries: zones.next,
            ready: Arc::new(AtomicBool::new(false)),
        });
    }

    /// Starts the readback of the frame `finish` ended, once it is submitted.
    pub fn submitted(&mut self) {
        let Some(index) = self.claimed.take() else {
            return;
        };
        let slot = &self.slots[index];
        let Some(pending) = &slot.pending else {
            return;
        };
        let ready = Arc::clone(&pending.ready);
        slot.readback
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                if result.is_ok() {
                    ready.store(true, Ordering::Release);
                }
            });
    }

    /// Delivers the results of every frame that has them, after waiting for
    /// the frames in flight when `wait` is set.
    pub fn collect(&mut self, gpu: &Gpu, wait: bool) {
        let in_flight = self.slots.iter().any(|slot| slot.pending.is_some());
        let _ = gpu.device.poll(if wait && in_flight {
            wgpu::PollType::wait_indefinitely()
        } else {
            wgpu::PollType::Poll
        });
        let mut done: Vec<usize> = (0..self.slots.len())
            .filter(|&index| {
                self.slots[index]
                    .pending
                    .as_ref()
                    .is_some_and(|pending| pending.ready.load(Ordering::Acquire))
            })
            .collect();
        done.sort_by_key(|&index| {
            self.slots[index]
                .pending
                .as_ref()
                .map(|pending| pending.frame)
        });
        for index in done {
            self.deliver(index);
        }
    }

    /// Blocks until every frame in flight has been delivered. `last` is the
    /// submission of the last frame that may be in flight: it is waited for
    /// first, so that work submitted after it does not hold the results up.
    pub fn flush(&mut self, gpu: &Gpu, last: Option<&wgpu::SubmissionIndex>) {
        let mut last = last.cloned();
        while self.slots.iter().any(|slot| slot.pending.is_some()) {
            let _ = gpu.device.poll(wgpu::PollType::Wait {
                submission_index: last.take(),
                timeout: None,
            });
            self.collect(gpu, false);
        }
    }

    /// Reads a slot's results and keeps them as a profile.
    fn deliver(&mut self, index: usize) {
        let slot = &mut self.slots[index];
        let Some(pending) = slot.pending.take() else {
            return;
        };
        let Ok(mapped) = slot.readback.slice(..).get_mapped_range() else {
            slot.readback.unmap();
            return;
        };
        let (zones, counters) = {
            let words: &[u8] = &mapped;
            let timestamps: Vec<u64> =
                bytemuck::pod_collect_to_vec(&words[..pending.queries as usize * 8]);
            let rays: Vec<u32> = bytemuck::pod_collect_to_vec(&words[TIMESTAMP_BYTES as usize..]);
            (
                zones_of(&pending.spans, &timestamps, self.period),
                ray_counters(&rays),
            )
        };
        drop(mapped);
        slot.readback.unmap();
        self.ready.push(GpuProfile {
            frame: pending.frame,
            zones,
            counters,
        });
    }
}

/// The zones of `spans` with times in milliseconds from the first timestamp.
fn zones_of(spans: &[Span], timestamps: &[u64], period: f64) -> Vec<GpuZone> {
    let Some(&first) = timestamps.first() else {
        return Vec::new();
    };
    let milliseconds = |ticks: u64| ticks as f64 * period / NANOSECONDS_PER_MILLISECOND;
    spans
        .iter()
        .map(|span| {
            let begin = timestamps[span.begin as usize].saturating_sub(first);
            let end = timestamps[span.end as usize].saturating_sub(first);
            GpuZone {
                name: span.name,
                parent: span.parent,
                begin_ms: milliseconds(begin),
                duration_ms: milliseconds(end.saturating_sub(begin)),
            }
        })
        .collect()
}

/// The counters the ray words hold.
fn ray_counters(words: &[u32]) -> Vec<GpuCounter> {
    if words.len() < RAY_WORDS {
        return Vec::new();
    }
    let wide = |low: usize| u64::from(words[low]) | u64::from(words[low + 1]) << 32;
    let counter = |name: &'static str, value: u64| GpuCounter {
        name,
        value: value as f64,
    };
    vec![
        counter("gpu/shadow rays", u64::from(words[0])),
        counter("gpu/shadow steps", wide(1)),
        counter("gpu/ao rays", u64::from(words[3])),
        counter("gpu/ao steps", wide(4)),
    ]
}
