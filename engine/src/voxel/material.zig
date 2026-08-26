//! Material table.
//!
//! A voxel stores one `u8`: an index into `table`. Index 0 is air and means
//! empty; every other index is solid. Out-of-range indices resolve to air
//! rather than reading past the table, so a corrupt voxel cannot crash a lookup.
//!
//! Indices are persistent data: voxels store them, so entries may be appended
//! but must not be reordered. `test "indices never move"` is what holds that.
//!
//! # Properties
//!
//! One row per material, holding every property of that material, grouped by the
//! part of the engine that reads it. Each group lives in its own file with the
//! code that consumes it: `physical` for mass and load, `contact` for what
//! happens where two bodies touch, `fracture` for what a break leaves behind,
//! `appearance` for how the raymarcher shades it.
//!
//! A material has two failure limits, not one: `physical.strength` for a load
//! standing on it and that times `physical.toughness` for a load arriving all at
//! once. Leaves are the clearest case -- they hold up almost nothing and survive
//! almost any fall.
//!
//! Every property has a default, and the defaults are air's values, so adding a
//! property touches only the rows that care about it.
//!
//! `render/Scene.zig` flattens the `appearance` column into a buffer the shader
//! reads, so a new entry needs no shader edit; one left at the default
//! appearance renders black.
//!
//! Thread safety: none needed. Every declaration here is comptime data or a pure
//! function of it.
const std = @import("std");

pub const physical = @import("material/physical.zig");
pub const contact = @import("material/contact.zig");
pub const fracture = @import("material/fracture.zig");
pub const appearance = @import("material/appearance.zig");

pub const Material = struct {
    /// Display name. Not used for lookup.
    name: []const u8,
    physical: physical.Physical = .{},
    contact: contact.Contact = .{},
    fracture: fracture.Fracture = .{},
    appearance: appearance.Appearance = .{},
};

/// Empty space. Always index 0; `Chunk` and `Grid` treat it as "no voxel".
pub const air: u8 = 0;
pub const concrete: u8 = 1;
pub const wood: u8 = 2;
pub const stone: u8 = 3;
pub const brick: u8 = 4;
pub const glass: u8 = 5;
pub const steel: u8 = 6;
pub const ice: u8 = 7;
pub const dirt: u8 = 8;
pub const plaster: u8 = 9;
pub const rubber: u8 = 10;
pub const asphalt: u8 = 11;
pub const leaves: u8 = 12;
pub const grass: u8 = 13;
pub const sand: u8 = 14;
pub const copper: u8 = 15;
pub const plastic: u8 = 16;
pub const cloth: u8 = 17;

pub const table = [_]Material{
    .{ .name = "air" },
    .{
        .name = "concrete",
        .physical = .{ .density = 2400, .strength = 1600, .toughness = 0.6 },
        .contact = .{ .friction = 0.7, .restitution = 0.0 },
        .fracture = .{ .min_fragment_voxels = 4, .max_rubble_voxels = 64 },
        .appearance = .{ .albedo = .{ 0.70, 0.69, 0.66 }, .roughness = 0.85, .grain = 0.10 },
    },
    .{
        .name = "wood",
        .physical = .{ .density = 500, .strength = 480, .toughness = 3 },
        .contact = .{ .friction = 0.45, .restitution = 0.15 },
        .fracture = .{ .min_fragment_voxels = 2, .max_rubble_voxels = 32 },
        .appearance = .{ .albedo = .{ 0.52, 0.34, 0.19 }, .roughness = 0.60, .grain = 0.15 },
    },
    .{
        .name = "stone",
        .physical = .{ .density = 2700, .strength = 2000, .toughness = 0.5 },
        .contact = .{ .friction = 0.6, .restitution = 0.0 },
        .fracture = .{ .min_fragment_voxels = 6, .max_rubble_voxels = 64 },
        .appearance = .{ .albedo = .{ 0.45, 0.45, 0.47 }, .roughness = 0.80, .grain = 0.13 },
    },
    .{
        .name = "brick",
        .physical = .{ .density = 1900, .strength = 1000, .toughness = 0.6 },
        .contact = .{ .friction = 0.65, .restitution = 0.0 },
        .fracture = .{ .min_fragment_voxels = 3, .max_rubble_voxels = 64 },
        .appearance = .{ .albedo = .{ 0.55, 0.24, 0.18 }, .roughness = 0.80, .grain = 0.16 },
    },
    .{
        .name = "glass",
        .physical = .{ .density = 2500, .strength = 240, .toughness = 0.2 },
        .contact = .{ .friction = 0.4, .restitution = 0.3 },
        .fracture = .{ .min_fragment_voxels = 1, .max_rubble_voxels = 24 },
        .appearance = .{ .albedo = .{ 0.78, 0.88, 0.90 }, .roughness = 0.06, .transmission = 0.92 },
    },
    .{
        .name = "steel",
        .physical = .{ .density = 7850, .strength = 8000, .toughness = 5 },
        .contact = .{ .friction = 0.5, .restitution = 0.4 },
        .fracture = .{ .min_fragment_voxels = 8, .max_rubble_voxels = 24 },
        .appearance = .{ .albedo = .{ 0.60, 0.62, 0.66 }, .roughness = 0.28, .metalness = 1.0, .grain = 0.03 },
    },
    .{
        .name = "ice",
        .physical = .{ .density = 917, .strength = 160, .toughness = 0.25 },
        .contact = .{ .friction = 0.05, .restitution = 0.1 },
        .fracture = .{ .min_fragment_voxels = 2, .max_rubble_voxels = 32 },
        .appearance = .{ .albedo = .{ 0.76, 0.88, 0.94 }, .roughness = 0.12, .transmission = 0.70, .grain = 0.04 },
    },
    .{
        .name = "dirt",
        .physical = .{ .density = 1500, .strength = 40, .toughness = 2 },
        .contact = .{ .friction = 0.8, .restitution = 0.0 },
        .fracture = .{ .min_fragment_voxels = 1, .max_rubble_voxels = 96 },
        .appearance = .{ .albedo = .{ 0.33, 0.25, 0.15 }, .roughness = 1.00, .grain = 0.22 },
    },
    .{
        .name = "plaster",
        .physical = .{ .density = 800, .strength = 400, .toughness = 0.5 },
        .contact = .{ .friction = 0.6, .restitution = 0.0 },
        .fracture = .{ .min_fragment_voxels = 1, .max_rubble_voxels = 48 },
        .appearance = .{ .albedo = .{ 0.88, 0.86, 0.82 }, .roughness = 0.90, .grain = 0.06 },
    },
    .{
        .name = "rubber",
        .physical = .{ .density = 1100, .strength = 320, .toughness = 25 },
        .contact = .{ .friction = 1.0, .restitution = 0.75 },
        .fracture = .{ .min_fragment_voxels = 2, .max_rubble_voxels = 32 },
        .appearance = .{ .albedo = .{ 0.11, 0.11, 0.12 }, .roughness = 0.55, .grain = 0.05 },
    },
    .{
        .name = "asphalt",
        .physical = .{ .density = 2300, .strength = 800, .toughness = 1.5 },
        .contact = .{ .friction = 0.75, .restitution = 0.0 },
        .fracture = .{ .min_fragment_voxels = 4, .max_rubble_voxels = 64 },
        .appearance = .{ .albedo = .{ 0.20, 0.20, 0.22 }, .roughness = 0.90, .grain = 0.18 },
    },
    .{
        .name = "leaves",
        .physical = .{ .density = 120, .strength = 16, .toughness = 60 },
        .contact = .{ .friction = 0.75, .restitution = 0.05 },
        .fracture = .{ .min_fragment_voxels = 1, .max_rubble_voxels = 48 },
        .appearance = .{ .albedo = .{ 0.18, 0.34, 0.14 }, .roughness = 0.95, .grain = 0.30 },
    },
    .{
        .name = "grass",
        .physical = .{ .density = 1400, .strength = 48, .toughness = 25 },
        .contact = .{ .friction = 0.85, .restitution = 0.0 },
        .fracture = .{ .min_fragment_voxels = 1, .max_rubble_voxels = 96 },
        .appearance = .{ .albedo = .{ 0.24, 0.36, 0.16 }, .roughness = 1.00, .grain = 0.26 },
    },
    .{
        .name = "sand",
        .physical = .{ .density = 1600, .strength = 12, .toughness = 2 },
        .contact = .{ .friction = 0.90, .restitution = 0.0 },
        .fracture = .{ .min_fragment_voxels = 1, .max_rubble_voxels = 96 },
        .appearance = .{ .albedo = .{ 0.76, 0.68, 0.48 }, .roughness = 1.00, .grain = 0.20 },
    },
    .{
        .name = "copper",
        .physical = .{ .density = 8900, .strength = 3600, .toughness = 6 },
        .contact = .{ .friction = 0.55, .restitution = 0.35 },
        .fracture = .{ .min_fragment_voxels = 3, .max_rubble_voxels = 24 },
        .appearance = .{ .albedo = .{ 0.72, 0.42, 0.28 }, .roughness = 0.35, .metalness = 1.0, .grain = 0.05 },
    },
    .{
        .name = "plastic",
        .physical = .{ .density = 950, .strength = 280, .toughness = 6 },
        .contact = .{ .friction = 0.35, .restitution = 0.55 },
        .fracture = .{ .min_fragment_voxels = 2, .max_rubble_voxels = 32 },
        .appearance = .{ .albedo = .{ 0.26, 0.42, 0.58 }, .roughness = 0.30, .grain = 0.02 },
    },
    .{
        .name = "cloth",
        .physical = .{ .density = 350, .strength = 32, .toughness = 40 },
        .contact = .{ .friction = 0.95, .restitution = 0.0 },
        .fracture = .{ .min_fragment_voxels = 1, .max_rubble_voxels = 32 },
        .appearance = .{ .albedo = .{ 0.52, 0.19, 0.17 }, .roughness = 1.00, .grain = 0.12 },
    },
};

/// Look up a material by voxel index. Out-of-range indices return air.
pub fn get(index: u8) Material {
    return if (index < table.len) table[index] else table[0];
}

test "indices never move" {
    const pinned = [_]struct { index: u8, name: []const u8 }{
        .{ .index = air, .name = "air" },
        .{ .index = concrete, .name = "concrete" },
        .{ .index = wood, .name = "wood" },
        .{ .index = stone, .name = "stone" },
        .{ .index = brick, .name = "brick" },
        .{ .index = glass, .name = "glass" },
        .{ .index = steel, .name = "steel" },
        .{ .index = ice, .name = "ice" },
        .{ .index = dirt, .name = "dirt" },
        .{ .index = plaster, .name = "plaster" },
        .{ .index = rubber, .name = "rubber" },
        .{ .index = asphalt, .name = "asphalt" },
        .{ .index = leaves, .name = "leaves" },
        .{ .index = grass, .name = "grass" },
        .{ .index = sand, .name = "sand" },
        .{ .index = copper, .name = "copper" },
        .{ .index = plastic, .name = "plastic" },
        .{ .index = cloth, .name = "cloth" },
    };
    for (pinned) |p| try std.testing.expectEqualStrings(p.name, get(p.index).name);
    try std.testing.expect(table.len >= pinned.len);
}

test "an out-of-range index reads as air" {
    try std.testing.expectEqualStrings("air", get(200).name);
    try std.testing.expectEqualStrings("air", get(@intCast(table.len)).name);
}
