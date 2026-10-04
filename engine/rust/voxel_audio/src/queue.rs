//! A bounded queue between one producing and one consuming thread.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

/// A bounded single-producer single-consumer queue. The producer and the
/// consumer never touch the same slot at once, so each slot's lock is never
/// contended and neither side ever waits.
pub struct Queue<T> {
    /// The slots; one stays unused so that full and empty differ.
    slots: Vec<Mutex<Option<T>>>,
    /// The index of the next slot to write.
    head: AtomicUsize,
    /// The index of the next slot to read.
    tail: AtomicUsize,
}

impl<T> Queue<T> {
    /// Creates a queue of `capacity` slots, at least two, one of which stays
    /// unused.
    pub fn new(capacity: usize) -> Self {
        let slots = (0..capacity.max(2)).map(|_| Mutex::new(None)).collect();
        Self {
            slots,
            head: AtomicUsize::new(0),
            tail: AtomicUsize::new(0),
        }
    }

    /// Appends a value from the producer thread; hands it back when the queue is
    /// full.
    pub fn push(&self, value: T) -> Result<(), T> {
        let head = self.head.load(Ordering::Relaxed);
        let next = (head + 1) % self.slots.len();
        if next == self.tail.load(Ordering::Acquire) {
            return Err(value);
        }
        if let Some(slot) = self.slots.get(head) {
            *slot.lock().unwrap_or_else(PoisonError::into_inner) = Some(value);
        }
        self.head.store(next, Ordering::Release);
        Ok(())
    }

    /// Removes the oldest value from the consumer thread.
    pub fn pop(&self) -> Option<T> {
        let tail = self.tail.load(Ordering::Relaxed);
        if tail == self.head.load(Ordering::Acquire) {
            return None;
        }
        let value = self
            .slots
            .get(tail)
            .and_then(|slot| slot.lock().unwrap_or_else(PoisonError::into_inner).take());
        self.tail
            .store((tail + 1) % self.slots.len(), Ordering::Release);
        value
    }
}
