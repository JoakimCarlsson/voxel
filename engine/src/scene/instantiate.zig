//! Instantiation helpers that turn asset documents into scene objects and bodies.
const assets = @import("assets");
const physics = @import("physics");
const voxel = @import("voxel");

const object_mod = @import("object.zig");
const body_link = @import("body_link.zig");

const Body = physics.Body;
const Transform = @import("core").math.Transform;

pub const Instance = struct {
    name: []const u8 = "",
    transform: Transform = .identity,
};

pub fn bodyKind(kind: assets.BodyKind) Body.Kind {
    return switch (kind) {
        .static => .static,
        .dynamic => .dynamic,
        .kinematic => .kinematic,
        .sensor => .sensor,
    };
}

pub fn placeBody(world: anytype, object_transform: Transform, template: assets.Body, chunks: []const assets.ChunkData) !Body.Id {
    const id = try world.sim.addBody(bodyKind(template.kind));
    errdefer world.sim.removeBody(id);

    const body = world.sim.get(id).?;
    body.anchor_below = template.anchor_below;
    body.layer = template.layer;
    body.hidden = template.hidden;

    for (chunks) |chunk_data| {
        const chunk = try body.grid.chunkAtAlloc(world.gpa, chunk_data.coord);
        @memcpy(&chunk.mat, chunk_data.materials);
        chunk.rebuildOccupancy();
    }
    try body.grid.resync(world.gpa);
    body.dirty = true;
    try body.refresh(world.gpa);

    const body_world = object_mod.compose(object_transform, template.local);
    body.rot = body_world.rot;
    body.pos = body_world.toWorld(body.com);
    body.anchorSleepTest();
    world.sim.invalidateIndex();
    return id;
}

pub fn linkPolicy(policy: assets.BodyLostPolicy) body_link.BodyLostPolicy {
    return body_link.fromAsset(policy);
}
