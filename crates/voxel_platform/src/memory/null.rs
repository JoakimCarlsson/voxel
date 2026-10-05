//! Resident memory on a platform with no backend.

/// Returns zero: this platform cannot report resident memory.
pub(super) fn resident_bytes() -> u64 {
    0
}
