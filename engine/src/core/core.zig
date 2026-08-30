//! `core` is L0: it imports the Zig standard library and nothing else. No OS
//! calls, no Vulkan, no allocator of its own.
//!
//! This file is the module's curated public surface. Anything not re-exported
//! here is internal to `core/` and may change without notice.
//!
//! Units throughout the engine: metres, seconds, kilograms, radians.
//! Right-handed, +Y up.
//!
//! Thread safety: none, except `profile`, which is process-wide
//! instrumentation.
pub const constants = @import("constants.zig");
pub const math = @import("math/math.zig");
pub const containers = @import("containers/containers.zig");
pub const profile = @import("profile/profile.zig");
pub const ray = @import("math/ray.zig");

/// What one simulation step did. Counters only, so every layer may write one.
pub const Stats = @import("stats.zig");

pub const Vec3 = math.Vec3;
pub const IVec3 = math.IVec3;
pub const Quat = math.Quat;
pub const Mat3 = math.Mat3;
pub const Transform = math.Transform;
pub const Ray = math.Ray;

pub const Handle = containers.Handle;
pub const SlotMap = containers.SlotMap;

test "every core module is referenced, so its tests are in the test binary" {
    _ = constants;
    _ = math;
    _ = containers;
    _ = profile;
    _ = Stats;
}
