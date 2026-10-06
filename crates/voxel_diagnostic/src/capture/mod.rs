//! Reading a capture file, summarising its frames and exporting a trace.

mod reader;
mod stats;
mod trace;

pub use reader::{Event, Reader, load};
pub use stats::{CounterStatistic, Distribution, Statistic, Summary, summarize};
pub use trace::trace_json;
