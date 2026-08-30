//! How a material looks: what the raymarcher needs to shade one of its voxels.
//!
//! A microfacet surface: four numbers plus a colour. `renderer/render_world.zig`
//! flattens this column into the buffer the shader reads, so a material's look
//! is authored here and nowhere else.
//!
//! Colours are what the compositor writes out. Nothing in the renderer applies
//! a transfer function, so these are display-space values, not linear ones.
//!
//! Thread safety: none needed. Every declaration here is comptime data or a
//! pure function of it.
const std = @import("std");
const material = @import("../material.zig");

pub const Appearance = struct {
    /// Diffuse colour, each component in [0, 1]. For a metal this is the
    /// reflectance tint; for a transmissive material it is also the tint light
    /// picks up crossing one voxel of it.
    albedo: [3]f32 = .{ 0, 0, 0 },

    /// Microfacet roughness in [0.06, 1]. 0.06 is a mirror, 1 is chalk. The
    /// shader clamps to that floor: a narrower lobe than that falls between
    /// pixels and sparkles as the camera moves.
    roughness: f32 = 1,

    /// 0 for a dielectric, 1 for a metal. Fractions read as a painted metal.
    metalness: f32 = 0,

    /// Fraction of light that crosses the voxel instead of stopping at it, in
    /// [0, 1]. At or above `min_transmission` the material also stops occluding
    /// shadow rays.
    transmission: f32 = 0,

    /// Per-voxel albedo variation, in [0, 1]. Scales a hash of the voxel's own
    /// coordinate. 1 swings a voxel between black and double brightness; useful
    /// values are under 0.25.
    grain: f32 = 0,
};

/// Transmission at or above which a material stops occluding a shadow ray.
pub const min_transmission: f32 = 0.5;

/// Appearance for a voxel index. Air and unknown indices give the default,
/// which is black and fully opaque.
pub fn appearance(index: u8) Appearance {
    return material.get(index).appearance;
}

test "glass and ice let light through and nothing else does" {
    try std.testing.expect(appearance(material.glass).transmission >= min_transmission);
    try std.testing.expect(appearance(material.ice).transmission >= min_transmission);
    try std.testing.expect(appearance(material.concrete).transmission == 0);
    try std.testing.expect(appearance(material.air).transmission == 0);
}

test "every solid material has a colour and a usable roughness" {
    for (material.table[1..], 1..) |m, i| {
        const a = m.appearance;
        const lit = a.albedo[0] + a.albedo[1] + a.albedo[2];
        std.testing.expect(lit > 0) catch |err| {
            std.debug.print("material {d} '{s}' has no albedo\n", .{ i, m.name });
            return err;
        };
        try std.testing.expect(a.roughness >= 0.06 and a.roughness <= 1);
        try std.testing.expect(a.grain >= 0 and a.grain <= 1);
    }
}

test "only steel is metal" {
    try std.testing.expectEqual(@as(f32, 1), appearance(material.steel).metalness);
    try std.testing.expectEqual(@as(f32, 0), appearance(material.wood).metalness);
}
