//! Running the phases of the step over blocks on the task pool.
//!
//! Every phase is a range split into blocks of a fixed grain. A block's output
//! is stored under its block index, so merging the outputs in block order gives
//! the result of a single run over the whole range whatever the thread count.

use std::ops::Range;
use std::sync::OnceLock;
use voxel_tasks::Pool;

/// Calls a body with each block of `[0, count)` on the pool, or once with the
/// whole range when there is no pool or at most one block.
pub(crate) fn run<F>(pool: Option<&Pool>, count: usize, grain: usize, body: F)
where
    F: Fn(Range<usize>) + Sync,
{
    match pool {
        Some(pool) => pool.parallel_for(count, grain, |begin, end| body(begin..end)),
        None if count != 0 => body(0..count),
        None => {}
    }
}

/// Like [`run`], but splits only a range of at least two grains, so a
/// smaller range runs as one block on the calling thread.
pub(crate) fn run_split<F>(pool: Option<&Pool>, count: usize, grain: usize, body: F)
where
    F: Fn(Range<usize>) + Sync,
{
    run(pool.filter(|_| count >= 2 * grain), count, grain, body);
}

/// Runs a function over the blocks of `[0, count)` with [`run_split`]
/// and returns the outputs in block order.
pub(crate) fn map<T, F>(pool: Option<&Pool>, count: usize, grain: usize, block: F) -> Vec<T>
where
    T: Send + Sync,
    F: Fn(Range<usize>) -> T + Sync,
{
    let slots: Vec<OnceLock<T>> = (0..count.div_ceil(grain))
        .map(|_| OnceLock::new())
        .collect();
    run_split(pool, count, grain, |range| {
        let index = range.start / grain;
        let stored = slots[index].set(block(range));
        assert!(stored.is_ok(), "a block ran twice");
    });
    slots.into_iter().filter_map(OnceLock::into_inner).collect()
}
