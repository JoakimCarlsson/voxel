//! Binary asset documents: prefabs and levels.
//!
//! This module owns file formats only. It parses, validates and writes authored
//! data, but it does not create simulation bodies or scene objects.
//!
//! Thread safety: loaded documents are immutable until `deinit`.
const std = @import("std");

pub const format = @import("format.zig");
pub const prefab = @import("prefab.zig");
pub const level = @import("level.zig");
pub const writer = @import("writer.zig");

pub const BodyKind = format.BodyKind;
pub const BodyLostPolicy = format.BodyLostPolicy;
pub const AssetEncoding = format.AssetEncoding;
pub const Prefab = prefab.Prefab;
pub const Object = prefab.Object;
pub const Body = prefab.Body;
pub const ChunkData = prefab.ChunkData;
pub const NestedPrefab = prefab.NestedPrefab;
pub const Level = level.Level;
pub const PlacedPrefab = level.PlacedPrefab;

test "every assets module is referenced, so its tests are in the test binary" {
    _ = format;
    _ = prefab;
    _ = level;
    _ = writer;
    _ = std;
}
