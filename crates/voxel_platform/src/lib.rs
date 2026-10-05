//! The operating system behind cfg.
//!
//! Owns directory watching and process memory queries. Each module picks its
//! implementation by cfg and falls back to a null one where a platform has no
//! backend, so callers never branch on the operating system.
//!
//! - [`memory`]: [`memory::resident_bytes`], the resident set of the process;
//!   `/proc/self/statm` on Linux, the `memory-stats` crate on Windows and
//!   macOS, zero elsewhere.
//! - [`watch`]: [`watch::Watch`], a recursive directory watcher that queues
//!   filtered changes until drained, built on `notify` (inotify,
//!   ReadDirectoryChangesW, FSEvents) with a null backend where `notify` does
//!   not run.

pub mod memory;
pub mod watch;
