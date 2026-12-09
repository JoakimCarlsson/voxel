//! Running independent jobs on whatever threads the caller has.
//!
//! The destruction of a large grid is made of pieces of work that do not
//! depend on each other: the layers a hole reaches, the boxes around the
//! places that failed, the pieces that came loose. This crate starts no
//! threads for them. Whoever calls it hands in a [`Spread`], and what is
//! found is the same whether the jobs ran one after another or at once.

use std::sync::{Mutex, PoisonError};

/// Runs independent jobs, on several threads when it has them.
pub trait Spread: Sync {
    /// Calls `job` once with every index below `count` and returns when
    /// every call has returned. The calls may run at once on several threads
    /// and in any order.
    fn each(&self, count: usize, job: &(dyn Fn(usize) + Sync));
}

/// Runs every job on the calling thread, in order.
#[derive(Clone, Copy, Debug, Default)]
pub struct Alone;

impl Spread for Alone {
    /// Calls `job` with every index below `count`, in ascending order.
    fn each(&self, count: usize, job: &(dyn Fn(usize) + Sync)) {
        for index in 0..count {
            job(index);
        }
    }
}

/// Returns what `job` gives for every index below `count`, in index order,
/// with the calls spread by `spread`.
pub fn gather<T: Send>(
    spread: &dyn Spread,
    count: usize,
    job: impl Fn(usize) -> T + Sync,
) -> Vec<T> {
    if count == 1 {
        return vec![job(0)];
    }
    let slots: Vec<Mutex<Option<T>>> = (0..count).map(|_| Mutex::new(None)).collect();
    spread.each(count, &|index| {
        let found = job(index);
        *slots[index].lock().unwrap_or_else(PoisonError::into_inner) = Some(found);
    });
    slots
        .into_iter()
        .filter_map(|slot| slot.into_inner().unwrap_or_else(PoisonError::into_inner))
        .collect()
}

/// Calls `job` with every item of `items`, each handed to exactly one call,
/// with the calls spread by `spread`.
pub fn each_mut<T: Send>(spread: &dyn Spread, items: &mut [T], job: impl Fn(usize, &mut T) + Sync) {
    if let [only] = items {
        job(0, only);
        return;
    }
    let slots: Vec<Mutex<&mut T>> = items.iter_mut().map(Mutex::new).collect();
    spread.each(slots.len(), &|index| {
        let mut item = slots[index].lock().unwrap_or_else(PoisonError::into_inner);
        job(index, &mut item);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The results come back in index order and every item is visited once.
    #[test]
    fn jobs_run_once_each_and_results_keep_their_order() {
        let squares = gather(&Alone, 5, |index| index * index);
        assert_eq!(squares, vec![0, 1, 4, 9, 16]);
        let mut items = vec![1, 2, 3];
        each_mut(&Alone, &mut items, |index, item| *item += index);
        assert_eq!(items, vec![1, 3, 5]);
        assert!(gather(&Alone, 0, |index| index).is_empty());
    }
}
