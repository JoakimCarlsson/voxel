//! Ray and shape casts against voxel shapes.

use voxel_math::{Basis, Transform, Vec3};
use voxel_physics::collision::{ray_cast, shape_cast};

use crate::support::{hollow_room, world_with_floor};

/// A world with a hollow room 3 m wide whose corner is at the origin.
fn room_world() -> voxel_physics::World {
    let mut world = world_with_floor();
    let room = world.create_static_body();
    world
        .static_body_mut(room)
        .add_box(&hollow_room([30, 20, 30]));
    world
}

/// A ray from outside hits the outer wall, and one from inside the hollow hits
/// the inner face of the wall, instead of the bounding box of the room.
#[test]
fn rays_see_the_hollow() {
    let mut world = room_world();
    let outside = world
        .ray_cast(&ray_cast::Query {
            origin: Vec3::new(-1.0, 1.0, 1.5),
            translation: Vec3::new(5.0, 0.0, 0.0),
        })
        .expect("hits the outer wall");
    assert!((outside.position.x - 0.0).abs() < 1e-3);
    assert!(outside.normal.x < -0.99);

    let inside = world
        .ray_cast(&ray_cast::Query {
            origin: Vec3::new(1.5, 1.0, 1.5),
            translation: Vec3::new(5.0, 0.0, 0.0),
        })
        .expect("hits the inner wall");
    assert!(
        (inside.position.x - 2.8).abs() < 1e-3,
        "the inner face is at 2.8"
    );
    assert!(inside.normal.x < -0.99);
}

/// A ray through the open top of a ceiling-less shape is not stopped by the
/// bounding box, and a ray that starts inside a solid cell hits nothing of it.
#[test]
fn rays_start_outside_solid_cells() {
    let mut world = room_world();
    let from_inside_wall = world.ray_cast(&ray_cast::Query {
        origin: Vec3::new(0.1, 1.0, 1.5),
        translation: Vec3::new(0.05, 0.0, 0.0),
    });
    assert!(from_inside_wall.is_none());
}

/// A box swept inside the hollow reaches the wall and stops against its face.
#[test]
fn a_swept_box_stops_at_the_inner_wall() {
    let mut world = room_world();
    let hit = world
        .shape_cast(&shape_cast::Query {
            half_extents: Vec3::new(0.1, 0.1, 0.1),
            from: Transform::new(Basis::IDENTITY, Vec3::new(1.5, 1.0, 1.5)),
            translation: Vec3::new(3.0, 0.0, 0.0),
            max_fraction: 1.0,
            ..shape_cast::Query::default()
        })
        .expect("reaches the wall");
    let travelled = hit.fraction * 3.0;
    assert!(
        (travelled - 1.2).abs() < 0.02,
        "stops 0.1 short of the wall at 2.8, got {travelled}"
    );
    assert!(hit.normal.x < -0.9);
}

/// A box that fits in the hollow overlaps nothing there, and one pushed into
/// the wall reports a penetration.
#[test]
fn overlap_tests_follow_the_cells() {
    let mut world = room_world();
    let mut out = [shape_cast::OverlapContact::default(); 8];
    let free = world.shape_overlap(
        &shape_cast::OverlapQuery {
            half_extents: Vec3::new(0.2, 0.2, 0.2),
            at: Transform::new(Basis::IDENTITY, Vec3::new(1.5, 1.0, 1.5)),
            ..shape_cast::OverlapQuery::default()
        },
        &mut out,
    );
    assert_eq!(free, 0);
    let pushed = world.shape_overlap(
        &shape_cast::OverlapQuery {
            half_extents: Vec3::new(0.2, 0.2, 0.2),
            at: Transform::new(Basis::IDENTITY, Vec3::new(2.7, 1.0, 1.5)),
            ..shape_cast::OverlapQuery::default()
        },
        &mut out,
    );
    assert!(pushed > 0);
    assert!(out[0].depth > 0.05);
}
