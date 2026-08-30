//! Vector, quaternion and matrix types.
//!
//! One type per file; this file is the module's curated surface. Only what the
//! engine needs: positions, directions, orientations and inertia tensors.
//! Single precision throughout.
//!
//! Conventions: right-handed, +Y up, angles in radians. `Quat` is expected to be
//! unit length, and the operations that can denormalise it renormalise as they
//! go. `Mat3` is row-major.
//!
//! `Vec3` and `IVec3` are `extern struct` so their layout is guaranteed, which
//! matters where they are written to files or handed to a GPU.
//!
//! Degenerate inputs return a defined result rather than a NaN: normalising a
//! zero vector gives zero, and inverting a singular matrix gives null.
pub const Vec3 = @import("vec3.zig").Vec3;
pub const IVec3 = @import("ivec3.zig").IVec3;
pub const Quat = @import("quat.zig").Quat;
pub const Mat3 = @import("mat3.zig").Mat3;
pub const Transform = @import("transform.zig").Transform;
pub const Ray = @import("ray.zig").Ray;

test "every math module is referenced, so its tests are in the test binary" {
    _ = Vec3;
    _ = IVec3;
    _ = Quat;
    _ = Mat3;
    _ = Transform;
    _ = Ray;
}
