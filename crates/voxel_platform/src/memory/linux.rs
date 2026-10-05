//! Resident memory read from `/proc/self/statm`.

use std::fs;

/// Path of the kernel's per-process memory page counts.
const STATM: &str = "/proc/self/statm";

/// Returns the resident set of the process in bytes, or zero when the file
/// cannot be read or parsed.
pub(super) fn resident_bytes() -> u64 {
    let Ok(text) = fs::read_to_string(STATM) else {
        return 0;
    };
    resident_pages(&text).map_or(0, |pages| pages * rustix::param::page_size() as u64)
}

/// Parses the resident page count, the second field of a statm line.
fn resident_pages(statm: &str) -> Option<u64> {
    statm.split_whitespace().nth(1)?.parse().ok()
}
