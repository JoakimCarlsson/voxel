//! Process memory statistics.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
mod null;
#[cfg(any(windows, target_os = "macos"))]
mod portable;

#[cfg(target_os = "linux")]
use linux as backend;
#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
use null as backend;
#[cfg(any(windows, target_os = "macos"))]
use portable as backend;

/// Returns the bytes of the current process held in physical memory, or zero
/// where the platform cannot report it.
#[must_use]
pub fn resident_bytes() -> u64 {
    backend::resident_bytes()
}
