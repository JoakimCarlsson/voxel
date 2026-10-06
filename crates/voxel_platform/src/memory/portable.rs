//! Resident memory through the `memory-stats` crate.

/// Returns the physical memory of the process in bytes, or zero when the
/// operating system does not report it.
pub(super) fn resident_bytes() -> u64 {
    memory_stats::memory_stats().map_or(0, |usage| usage.physical_mem as u64)
}
