//! Links from authored scene objects to simulation bodies.
const std = @import("std");
const physics = @import("physics");

const Body = physics.Body;

pub const BodyLostPolicy = enum {
    detach,
    destroy_object,
    notify,
};

pub const BodyLink = struct {
    body: Body.Id = .none,
    policy: BodyLostPolicy = .detach,
    lost: bool = false,
};

pub const VoxelBody = struct {
    links: std.ArrayList(BodyLink) = .empty,

    pub fn deinit(self: *VoxelBody, gpa: std.mem.Allocator) void {
        self.links.deinit(gpa);
        self.* = undefined;
    }

    pub fn attach(self: *VoxelBody, gpa: std.mem.Allocator, body: Body.Id, policy: BodyLostPolicy) !void {
        try self.links.append(gpa, .{ .body = body, .policy = policy });
    }
};

pub fn fromAsset(policy: @import("assets").BodyLostPolicy) BodyLostPolicy {
    return switch (policy) {
        .detach => .detach,
        .destroy_object => .destroy_object,
        .notify => .notify,
    };
}
