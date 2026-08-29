//! Generational handles and a slot map keyed by them.
//!
//! One type per file; this file is the module's curated surface.
//!
//! `SlotMap(T)` stores values in stable slots and hands out `Handle(T)` values
//! that identify a slot plus the generation it was issued for. Removing an entry
//! bumps the slot's generation, so every handle to it stops resolving: `get`
//! returns null instead of the next occupant of that slot.
//!
//! Thread safety: none.
pub const Handle = @import("handle.zig").Handle;
pub const SlotMap = @import("slot_map.zig").SlotMap;

test "every container module is referenced, so its tests are in the test binary" {
    _ = Handle;
    _ = SlotMap;
}
