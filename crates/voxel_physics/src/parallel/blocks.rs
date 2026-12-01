//! Running the phases of the step over blocks on the task pool.
//!
//! Every phase is a range split into blocks of a fixed grain. A block's output
//! is stored under its block index, so merging the outputs in block order gives
//! the result of a single run over the whole range whatever the thread count.
#![allow(
    unsafe_code,
    clippy::undocumented_unsafe_blocks,
    reason = "each thread of a job takes the state with its own index, which no other thread touches"
)]

use std::ops::Range;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use voxel_tasks::Pool;

use crate::parallel::shared;

/// Calls a body with each block of `[0, count)` and the state of the thread
/// that runs it, growing `states` to one state per thread.
///
/// Threads claim blocks as they go, so which thread runs a block, and with it
/// which state the block sees, changes from run to run: the body must leave
/// in a state only what the caller merges without regard to order. A range of
/// less than two grains runs as one block on the calling thread with the
/// first state.
///
/// Sound because a job calls each thread with a distinct index below the
/// thread count, so no two threads take the same state.
pub(crate) fn run_with_state<S, F>(
    pool: Option<&Pool>,
    count: usize,
    grain: usize,
    states: &mut Vec<S>,
    body: F,
) where
    S: Default + Send,
    F: Fn(&mut S, Range<usize>) + Sync,
{
    let threads = pool.map_or(1, |pool| pool.thread_count() as usize);
    if states.len() < threads {
        states.resize_with(threads, S::default);
    }
    if count == 0 {
        return;
    }
    let Some(pool) = pool.filter(|_| count >= 2 * grain) else {
        body(&mut states[0], 0..count);
        return;
    };
    let next = AtomicUsize::new(0);
    let shared = shared::Slice::new(states.as_mut_slice());
    pool.run(|thread| {
        let state = unsafe { shared.get_mut(thread as usize) };
        loop {
            let begin = next.fetch_add(grain, Ordering::Relaxed);
            if begin >= count {
                return;
            }
            body(state, begin..count.min(begin + grain));
        }
    });
}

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
