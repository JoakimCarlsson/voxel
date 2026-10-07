//! The body state array as the constraint kernels see it: read and written by
//! slot, from several threads at once.
#![allow(
    unsafe_code,
    clippy::undocumented_unsafe_blocks,
    reason = "raw pointers into the shared body and contact arrays that the stage decomposition keeps disjoint"
)]

use crate::parallel::shared;
use voxel_math::Vec3;

use crate::solver::BodyState;

/// The solver state of every body, with the slots below `writable` the only
/// ones the kernels may change.
///
/// Several threads solve constraints of one colour through copies of this
/// view at the same time. That is sound because the constraints of a colour
/// share no writable body, and slots from `writable` on are only read.
#[derive(Clone, Copy)]
pub struct BodyStates<'a> {
    /// All slots: the active bodies, the dummy and the read-only statics.
    slots: shared::Slice<'a, BodyState>,
    /// Number of slots from the start that are writable.
    writable: u32,
}

impl<'a> BodyStates<'a> {
    /// Creates a view over the body states.
    ///
    /// # Safety
    ///
    /// While a copy of the view is used on several threads, no two threads may
    /// use the same writable slot, and no thread may read a writable slot that
    /// another thread writes. Slots from `writable` on must not be written by
    /// anything while the view lives. The stage runner guarantees this by
    /// giving each thread constraints of one colour, or a range of bodies, and
    /// by never overlapping two stages. Independent island jobs instead own
    /// every writable slot their constraints can read or write.
    pub unsafe fn new(states: &'a mut [BodyState], writable: u32) -> Self {
        Self {
            slots: shared::Slice::new(states),
            writable,
        }
    }

    /// Returns the underlying slots for the body integration stages.
    pub(crate) fn slots(&self) -> shared::Slice<'a, BodyState> {
        self.slots
    }

    /// Copies the state of a slot.
    pub(crate) fn load(&self, slot: u32) -> BodyState {
        unsafe { *self.slots.get(slot as usize) }
    }

    /// Replaces the velocities of a slot, ignoring read-only slots.
    pub(crate) fn store_velocities(&self, slot: u32, velocity: Vec3, angular_velocity: Vec3) {
        if slot < self.writable {
            let target = unsafe { self.slots.get_mut(slot as usize) };
            target.velocity = velocity;
            target.angular_velocity = angular_velocity;
        }
    }
}
