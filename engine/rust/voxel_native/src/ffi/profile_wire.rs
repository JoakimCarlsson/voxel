//! The byte layout captures, capture changes and summaries cross the boundary
//! in, built on the shared wire stream.

use voxel_diagnostic::capture::{CounterStatistic, Distribution, Event, Statistic, Summary};
use voxel_diagnostic::{Capture, Counter, Frame, Track, Zone};

use super::wire::{Reader, Writer};

/// The kind of an [`Event::Name`] record.
const EVENT_NAME: u32 = 0;
/// The kind of an [`Event::Startup`] record.
const EVENT_STARTUP: u32 = 1;
/// The kind of an [`Event::Frame`] record.
const EVENT_FRAME: u32 = 2;
/// The kind of an [`Event::DropFront`] record.
const EVENT_DROP_FRONT: u32 = 3;

/// Appends zones as a count and `u32 name, i32 parent, f64 begin, f64 duration`
/// each.
fn write_zones(out: &mut Writer, zones: &[Zone]) -> Result<(), String> {
    out.len(zones.len())?;
    for zone in zones {
        out.u32(zone.name);
        out.i32(zone.parent);
        out.f64(zone.begin_ms);
        out.f64(zone.duration_ms);
    }
    Ok(())
}

/// Appends a frame.
fn write_frame(out: &mut Writer, frame: &Frame) -> Result<(), String> {
    out.u64(frame.index);
    out.f64(frame.begin_ms);
    out.f64(frame.duration_ms);
    out.bool(frame.warmup);
    write_zones(out, &frame.cpu)?;
    write_zones(out, &frame.gpu)?;
    write_zones(out, &frame.workers)?;
    out.len(frame.counters.len())?;
    for counter in &frame.counters {
        out.u32(counter.name);
        out.f64(counter.value);
    }
    Ok(())
}

/// Reads zones.
fn read_zones(input: &mut Reader<'_>) -> Result<Vec<Zone>, String> {
    let count = input.count()?;
    let mut zones = Vec::with_capacity(count);
    for _ in 0..count {
        zones.push(Zone {
            name: input.u32()?,
            parent: input.i32()?,
            begin_ms: input.f64()?,
            duration_ms: input.f64()?,
        });
    }
    Ok(zones)
}

/// Reads a frame.
fn read_frame(input: &mut Reader<'_>) -> Result<Frame, String> {
    let index = input.u64()?;
    let begin_ms = input.f64()?;
    let duration_ms = input.f64()?;
    let warmup = input.bool()?;
    let cpu = read_zones(input)?;
    let gpu = read_zones(input)?;
    let workers = read_zones(input)?;
    let count = input.count()?;
    let mut counters = Vec::with_capacity(count);
    for _ in 0..count {
        counters.push(Counter {
            name: input.u32()?,
            value: input.f64()?,
        });
    }
    Ok(Frame {
        index,
        begin_ms,
        duration_ms,
        cpu,
        gpu,
        workers,
        counters,
        warmup,
    })
}

/// Encodes the changes a reader made.
pub(super) fn encode_events(events: &[Event]) -> Result<Vec<u8>, String> {
    let mut out = Writer::default();
    out.len(events.len())?;
    for event in events {
        match event {
            Event::Name { id, text } => {
                out.u32(EVENT_NAME);
                out.u32(*id);
                out.str(text)?;
            }
            Event::Startup(frame) => {
                out.u32(EVENT_STARTUP);
                write_frame(&mut out, frame)?;
            }
            Event::Frame(frame) => {
                out.u32(EVENT_FRAME);
                write_frame(&mut out, frame)?;
            }
            Event::DropFront => out.u32(EVENT_DROP_FRONT),
        }
    }
    Ok(out.bytes)
}

/// Decodes a capture: the names, an optional startup frame and the frames.
pub(super) fn decode_capture(bytes: &[u8]) -> Result<Capture, String> {
    let mut input = Reader::new(bytes);
    let mut capture = Capture::default();
    for _ in 0..input.count()? {
        capture.names.push(input.str()?);
    }
    if input.bool()? {
        capture.startup = Some(read_frame(&mut input)?);
    }
    for _ in 0..input.count()? {
        capture.frames.push_back(read_frame(&mut input)?);
    }
    Ok(capture)
}

/// Appends a distribution as six `f64`.
fn write_distribution(out: &mut Writer, value: &Distribution) {
    out.f64(value.mean_ms);
    out.f64(value.stddev_ms);
    out.f64(value.p50_ms);
    out.f64(value.p95_ms);
    out.f64(value.p99_ms);
    out.f64(value.max_ms);
}

/// The code of a track.
const fn track_code(track: Track) -> u8 {
    match track {
        Track::Cpu => 0,
        Track::Gpu => 1,
        Track::Worker => 2,
    }
}

/// Appends a zone statistic.
fn write_statistic(out: &mut Writer, value: &Statistic) -> Result<(), String> {
    out.str(&value.path)?;
    out.str(&value.name)?;
    out.u8(track_code(value.track));
    out.u64(value.depth as u64);
    out.f64(value.calls);
    out.f64(value.mean_ms);
    out.f64(value.self_ms);
    out.f64(value.stddev_ms);
    out.f64(value.p50_ms);
    out.f64(value.p95_ms);
    out.f64(value.p99_ms);
    out.f64(value.max_ms);
    Ok(())
}

/// Appends a counter statistic.
fn write_counter(out: &mut Writer, value: &CounterStatistic) -> Result<(), String> {
    out.str(&value.name)?;
    out.f64(value.mean);
    out.f64(value.min);
    out.f64(value.max);
    out.f64(value.last);
    Ok(())
}

/// Encodes a summary.
pub(super) fn encode_summary(summary: &Summary) -> Result<Vec<u8>, String> {
    let mut out = Writer::default();
    out.u64(summary.frames as u64);
    write_distribution(&mut out, &summary.frame);
    write_distribution(&mut out, &summary.gpu);
    out.len(summary.zones.len())?;
    for zone in &summary.zones {
        write_statistic(&mut out, zone)?;
    }
    out.len(summary.counters.len())?;
    for counter in &summary.counters {
        write_counter(&mut out, counter)?;
    }
    Ok(out.bytes)
}
