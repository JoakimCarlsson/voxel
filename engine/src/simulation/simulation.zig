//! The simulation: the body registry and the frame that advances it.
//!
//!   World      the registry, the shared storage, and the API a game calls
//!   step       the twelve phases and their order
//!   kinematic, collapse, impact, debris/, sensors   the phases themselves
//!   index      keeping the broadphase tree describing the current poses
//!   queries    the CPU query wrappers `World` re-exports as methods
//!   Character  a walking box a game drives, above `World`
//!   Stats      what one frame did
//!   Threads    how the parallel phases fan out
//!
//! `physics/` holds the algorithms and owns no state; `sim/` owns the state and
//! decides the order they run in. Nothing here knows a game exists; see
//! AGENTS.md invariant 15.
//!
//! Units: metres, seconds, kilograms, radians. Right-handed, +Y up.
//!
//! Thread safety: a `World` is owned by one thread. `step` may hand parts of a
//! phase to workers, and joins them before it returns.
const std = @import("std");

pub const World = @import("world.zig");
pub const Stats = @import("core").Stats;
pub const Threads = @import("jobs");
pub const step = @import("pipeline.zig");
pub const index = @import("physics").index;
pub const queries = @import("queries.zig");
pub const entities = @import("entities.zig");
pub const Character = @import("character.zig");
pub const kinematic = @import("kinematic.zig");
pub const collapse = @import("destruction").fracture;
pub const sensors = @import("sensors.zig");
pub const impact = @import("destruction").impact;
pub const debris = @import("destruction").debris;

pub const SensorEvent = sensors.SensorEvent;

/// Tests that drive a whole frame. See `integration.zig`.
const integration = @import("integration.zig");

test "every sim module is referenced, so its tests are in the test binary" {
    _ = integration;
    _ = World;
    _ = Stats;
    _ = Threads;
    _ = step;
    _ = index;
    _ = queries;
    _ = entities;
    _ = Character;
    _ = kinematic;
    _ = collapse;
    _ = sensors;
    _ = impact;
    _ = debris;
    _ = std;
}
