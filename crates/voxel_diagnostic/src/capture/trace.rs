//! Chrome trace event export of a capture.

use crate::format::{append_fixed, append_integer, quoted_json};
use crate::model::{Capture, Zone};

/// Digits after the point of every microsecond value.
const TRACE_PRECISION: usize = 3;

/// Microseconds in a millisecond.
const MICROSECONDS_PER_MILLISECOND: f64 = 1000.0;

/// Trace thread of the frame thread.
const CPU_THREAD: i64 = 1;

/// Trace thread of the graphics device.
const GPU_THREAD: i64 = 2;

/// Trace thread of the other threads.
const WORKER_THREAD: i64 = 3;

/// Appends a millisecond value as microseconds.
fn append_microseconds(out: &mut String, milliseconds: f64) {
    append_fixed(
        out,
        milliseconds * MICROSECONDS_PER_MILLISECOND,
        TRACE_PRECISION,
    );
}

/// Appends zones as complete events; those with unknown names are skipped.
fn append_zones(
    out: &mut String,
    zones: &[Zone],
    thread: i64,
    quoted: &[String],
    frame_begin_ms: f64,
    first: &mut bool,
) {
    for zone in zones {
        let Some(name) = quoted.get(zone.name as usize) else {
            continue;
        };
        out.push_str(if *first { "\n" } else { ",\n" });
        *first = false;
        out.push_str("{\"ph\":\"X\",\"pid\":1,\"tid\":");
        append_integer(out, thread);
        out.push_str(",\"name\":");
        out.push_str(name);
        out.push_str(",\"ts\":");
        append_microseconds(out, frame_begin_ms + zone.begin_ms);
        out.push_str(",\"dur\":");
        append_microseconds(out, zone.duration_ms);
        out.push('}');
    }
}

/// The capture as Chrome trace event JSON.
pub fn trace_json(capture: &Capture) -> String {
    let quoted: Vec<String> = capture.names.iter().map(|name| quoted_json(name)).collect();
    let mut out = String::from("{\"displayTimeUnit\":\"ms\",\"traceEvents\":[");
    let mut first = true;
    for (thread, label) in [
        (CPU_THREAD, "CPU"),
        (GPU_THREAD, "GPU"),
        (WORKER_THREAD, "Workers"),
    ] {
        out.push_str(if first { "\n" } else { ",\n" });
        first = false;
        out.push_str("{\"ph\":\"M\",\"pid\":1,\"tid\":");
        append_integer(&mut out, thread);
        out.push_str(",\"name\":\"thread_name\",\"args\":{\"name\":\"");
        out.push_str(label);
        out.push_str("\"}}");
    }
    if let Some(startup) = &capture.startup {
        append_zones(
            &mut out,
            &startup.cpu,
            CPU_THREAD,
            &quoted,
            startup.begin_ms,
            &mut first,
        );
        append_zones(
            &mut out,
            &startup.workers,
            WORKER_THREAD,
            &quoted,
            startup.begin_ms,
            &mut first,
        );
    }
    for frame in &capture.frames {
        append_zones(
            &mut out,
            &frame.workers,
            WORKER_THREAD,
            &quoted,
            frame.begin_ms,
            &mut first,
        );
        append_zones(
            &mut out,
            &frame.cpu,
            CPU_THREAD,
            &quoted,
            frame.begin_ms,
            &mut first,
        );
        append_zones(
            &mut out,
            &frame.gpu,
            GPU_THREAD,
            &quoted,
            frame.begin_ms,
            &mut first,
        );
        for counter in &frame.counters {
            let Some(name) = quoted.get(counter.name as usize) else {
                continue;
            };
            out.push_str(",\n{\"ph\":\"C\",\"pid\":1,\"name\":");
            out.push_str(name);
            out.push_str(",\"ts\":");
            append_microseconds(&mut out, frame.begin_ms);
            out.push_str(",\"args\":{\"value\":");
            append_fixed(&mut out, counter.value, TRACE_PRECISION);
            out.push_str("}}");
        }
    }
    out.push_str("\n]}\n");
    out
}
