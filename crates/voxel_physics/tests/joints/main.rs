//! Tests of joints: hinges with limits and motors, welds, what joined
//! bodies do to islands, sleeping and collision, and that the result does
//! not depend on the thread count.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "tests assert by panicking"
)]

use std::sync::Arc;

use voxel_math::{Basis, Quat, Transform, Vec3};
use voxel_physics::World;
use voxel_physics::body::{RigidHandle, StaticHandle};
use voxel_physics::joint::{self, Body, Definition, Frame, Hinge, Kind, Motor, Weld};
use voxel_physics::material::Material;
use voxel_physics::settings::Settings;
use voxel_physics::shape::Cuboid;
use voxel_physics::voxels::{PALETTE_SIZE, VoxelCollision};

/// The edge of a cell in metres.
const CELL: f32 = 0.1;

/// A solid cube of `n` cells along each edge, its low corner at the origin
/// of its body.
fn solid_cube(n: u32) -> Cuboid {
    let mut physical = [false; PALETTE_SIZE];
    for solid in physical.iter_mut().skip(9) {
        *solid = true;
    }
    let voxels = VoxelCollision::new(
        [n, n, n],
        CELL,
        vec![60; (n * n * n) as usize],
        &physical,
        &vec![Material::default(); PALETTE_SIZE],
    );
    let center = voxels.half_extents();
    Cuboid::from_voxels(Arc::new(voxels), Transform::new(Basis::IDENTITY, center))
}

/// A world with a static floor of voxels whose top face is at height zero.
fn world_with_floor() -> World {
    let mut world = World::new();
    let floor = world.create_static_body();
    let body = world.static_body_mut(floor);
    body.set_transform(&Transform::new(
        Basis::IDENTITY,
        Vec3::new(-15.0, -0.4, -15.0),
    ));
    let mut physical = [false; PALETTE_SIZE];
    for solid in physical.iter_mut().skip(9) {
        *solid = true;
    }
    let voxels = VoxelCollision::new(
        [300, 4, 300],
        CELL,
        vec![60; 300 * 4 * 300],
        &physical,
        &vec![Material::default(); PALETTE_SIZE],
    );
    let center = voxels.half_extents();
    body.add_box(&Cuboid::from_voxels(
        Arc::new(voxels),
        Transform::new(Basis::IDENTITY, center),
    ));
    world
}

/// Adds a cube of half a metre whose low corner is at a position.
fn add_cube(world: &mut World, position: Vec3) -> RigidHandle {
    let handle = world.create_rigid_body();
    let body = world.rigid_body_mut(handle);
    body.add_box(&solid_cube(5));
    body.set_position(position);
    handle
}

/// Adds a static body without shapes at a position.
fn add_post(world: &mut World, position: Vec3) -> StaticHandle {
    let handle = world.create_static_body();
    world.static_body_mut(handle).set_position(position);
    handle
}

/// Steps a world a number of times.
fn run(world: &mut World, steps: u32) {
    for _ in 0..steps {
        world.step();
    }
}

/// The frame of the world at a point, turned about `axis`, as a body sees
/// it.
fn frame_on(world: &World, body: Body, point: Vec3, axis: Vec3) -> Frame {
    let (origin, rotation) = match body {
        Body::Rigid(handle) => {
            let found = world.rigid_body(handle);
            (found.position(), found.rotation())
        }
        Body::Static(handle) => {
            let found = world.static_body(handle);
            (found.position(), found.rotation())
        }
    };
    Frame::along(point, axis).seen_from(origin, rotation)
}

/// A joint of a kind between two bodies at a point of the world, about the
/// z axis.
fn join(world: &mut World, a: RigidHandle, b: Body, point: Vec3, kind: Kind) -> joint::Handle {
    let axis = Vec3::new(0.0, 0.0, 1.0);
    let definition = Definition {
        body_a: Body::Rigid(a),
        body_b: b,
        frame_a: frame_on(world, Body::Rigid(a), point, axis),
        frame_b: frame_on(world, b, point, axis),
        kind,
        collide: false,
    };
    world.create_joint(&definition).unwrap()
}

/// Where the origin of the frame of a joint on its first body is in the
/// world.
fn anchor(world: &World, handle: joint::Handle) -> Vec3 {
    let definition = world.joint(handle).unwrap();
    let Body::Rigid(first) = definition.body_a else {
        panic!("the first body of a joint is rigid");
    };
    world
        .rigid_body(first)
        .transform()
        .transform_point(definition.frame_a.position)
}

/// A cube hung by a hinge from a point beside it swings about that point
/// and nowhere else: the hinge stays where it was made and the cube turns
/// about the axis of the hinge alone.
#[test]
fn a_hinge_holds_its_point_and_its_axis() {
    let mut world = World::new();
    let pivot = Vec3::new(0.0, 5.0, 0.0);
    let post = add_post(&mut world, pivot);
    let cube = add_cube(&mut world, Vec3::new(1.0, 4.75, -0.25));
    let hinge = join(
        &mut world,
        cube,
        Body::Static(post),
        pivot,
        Kind::Hinge(Hinge::default()),
    );
    let mut lowest = f32::MAX;
    for _ in 0..180 {
        world.step();
        let off = (anchor(&world, hinge) - pivot).length();
        assert!(off < 0.03, "the hinge is {off} m from its point");
        lowest = lowest.min(world.rigid_body(cube).position().y);
    }
    assert!(lowest < 4.0, "the cube swung down to {lowest}");
    let axis = world
        .rigid_body(cube)
        .rotation()
        .rotate(Vec3::new(0.0, 0.0, 1.0));
    assert!(axis.z > 0.999, "the axis of the cube leans to {axis:?}");
    assert!(world.rigid_body(cube).position().z > -0.27);
}

/// A hinge with limits stops at them: the cube swings down no further than
/// the lower limit lets it and comes to rest there.
#[test]
fn a_hinge_stops_at_its_limits() {
    let mut world = World::new();
    let pivot = Vec3::new(0.0, 5.0, 0.0);
    let post = add_post(&mut world, pivot);
    let cube = add_cube(&mut world, Vec3::new(1.0, 4.75, -0.25));
    let hinge = join(
        &mut world,
        cube,
        Body::Static(post),
        pivot,
        Kind::Hinge(Hinge {
            limit: Some((-0.4, 0.4)),
            ..Hinge::default()
        }),
    );
    let mut widest = 0.0_f32;
    for _ in 0..360 {
        world.step();
        widest = widest.max(world.joint_angle(hinge).unwrap().abs());
    }
    assert!(widest < 0.45, "the hinge opened to {widest}");
    let rest = world.joint_angle(hinge).unwrap().abs();
    assert!((rest - 0.4).abs() < 0.03, "the hinge rests at {rest}");
}

/// A motor turns what it drives at the speed it is set to, and no faster.
#[test]
fn a_motor_reaches_its_speed() {
    let mut world = World::new();
    let center = Vec3::new(0.25, 5.25, 0.25);
    let post = add_post(&mut world, center);
    let cube = add_cube(&mut world, Vec3::new(0.0, 5.0, 0.0));
    world.rigid_body_mut(cube).set_can_sleep(false);
    join(
        &mut world,
        cube,
        Body::Static(post),
        center,
        Kind::Hinge(Hinge {
            motor: Some(Motor {
                speed: -2.0,
                max_torque: 5000.0,
            }),
            ..Hinge::default()
        }),
    );
    run(&mut world, 120);
    let spin = world.rigid_body(cube).angular_velocity();
    assert!((spin.z - 2.0).abs() < 0.05, "the cube spins at {spin:?}");
    let off = (world.rigid_body(cube).world_center_of_mass() - center).length();
    assert!(off < 0.01, "the cube left its axle by {off} m");
}

/// A weld to a static body holds a cube out in the air where it was made.
#[test]
fn a_weld_holds_a_body_in_place() {
    let mut world = World::new();
    let post = add_post(&mut world, Vec3::new(0.0, 5.0, 0.0));
    let start = Vec3::new(1.0, 5.0, 0.0);
    let cube = add_cube(&mut world, start);
    world.rigid_body_mut(cube).set_can_sleep(false);
    join(
        &mut world,
        cube,
        Body::Static(post),
        Vec3::new(0.5, 5.0, 0.0),
        Kind::Weld(Weld::default()),
    );
    run(&mut world, 240);
    let moved = (world.rigid_body(cube).position() - start).length();
    assert!(moved < 0.03, "the welded cube sagged by {moved} m");
    let turned = world.rigid_body(cube).rotation().dot(Quat::IDENTITY).abs();
    assert!(turned > 0.9995, "the welded cube turned");
}

/// Two cubes welded while they overlap fall and land as one: the joint
/// keeps them from colliding with each other, and they keep their places
/// relative to each other.
#[test]
fn welded_bodies_move_as_one_and_do_not_collide() {
    let mut world = world_with_floor();
    let first = add_cube(&mut world, Vec3::new(0.0, 2.0, 0.0));
    let second = add_cube(&mut world, Vec3::new(0.3, 2.2, 0.0));
    join(
        &mut world,
        first,
        Body::Rigid(second),
        Vec3::new(0.4, 2.3, 0.25),
        Kind::Weld(Weld::default()),
    );
    let between = |world: &World| {
        let a = world.rigid_body(first);
        a.rotation()
            .conjugate()
            .rotate(world.rigid_body(second).position() - a.position())
    };
    let before = between(&world);
    for _ in 0..300 {
        world.step();
        let shift = (between(&world) - before).length();
        assert!(shift < 0.04, "the welded cubes shifted by {shift} m");
    }
    assert!(world.rigid_body(first).position().y < 0.6);
    assert_eq!(
        world.rigid_body(first).island(),
        world.rigid_body(second).island()
    );
}

/// A joint dies with either of its bodies, and a joint cannot be made of a
/// body with itself or with a static body first.
#[test]
fn a_joint_dies_with_its_bodies_and_checks_them() {
    let mut world = World::new();
    let post = add_post(&mut world, Vec3::ZERO);
    let first = add_cube(&mut world, Vec3::new(0.0, 1.0, 0.0));
    let second = add_cube(&mut world, Vec3::new(1.0, 1.0, 0.0));
    let weld = Kind::Weld(Weld::default());
    let to_post = join(&mut world, first, Body::Static(post), Vec3::ZERO, weld);
    let between = join(&mut world, first, Body::Rigid(second), Vec3::ZERO, weld);
    assert_eq!(world.joints().len(), 2);
    let mut wrong = *world.joint(between).unwrap();
    wrong.body_b = wrong.body_a;
    assert_eq!(world.create_joint(&wrong), Err(joint::Error::SameBody));
    wrong.body_a = Body::Static(post);
    assert_eq!(world.create_joint(&wrong), Err(joint::Error::FirstNotRigid));
    world.destroy_static_body(post).unwrap();
    assert!(!world.has_joint(to_post));
    assert!(world.has_joint(between));
    world.destroy_rigid_body(second).unwrap();
    assert!(!world.has_joint(between));
    assert!(world.joints().is_empty());
    run(&mut world, 3);
}

/// Builds a chain of hinged cubes that hangs from a post over a pile of
/// loose cubes, steps it and returns every pose.
fn chain_poses(threads: u32) -> Vec<(Vec3, Quat)> {
    let mut world = world_with_floor();
    world.set_settings(&Settings {
        worker_threads: threads,
        ..*world.settings()
    });
    let post = add_post(&mut world, Vec3::new(0.0, 4.0, 0.0));
    let mut bodies = Vec::new();
    let mut last = Body::Static(post);
    for link in 0..8 {
        let x = link as f32 * 0.6;
        let cube = add_cube(&mut world, Vec3::new(x + 0.05, 3.75, -0.25));
        join(
            &mut world,
            cube,
            last,
            Vec3::new(x, 4.0, 0.0),
            Kind::Hinge(Hinge::default()),
        );
        last = Body::Rigid(cube);
        bodies.push(cube);
    }
    for index in 0..40 {
        let place = Vec3::new(
            (index % 5) as f32 * 0.7 - 1.0,
            0.2 + (index / 5) as f32 * 0.6,
            -0.3 + (index % 3) as f32 * 0.1,
        );
        bodies.push(add_cube(&mut world, place));
    }
    run(&mut world, 240);
    bodies
        .iter()
        .map(|&body| {
            let found = world.rigid_body(body);
            (found.position(), found.rotation())
        })
        .collect()
}

/// Joints give the same bits whatever the number of worker threads.
#[test]
fn the_result_does_not_depend_on_the_thread_count() {
    let single = chain_poses(1);
    let several = chain_poses(4);
    assert_eq!(single, several);
    assert!(single.iter().all(|(place, _)| place.y.is_finite()));
}

/// Two hinged cubes that lie on the floor fall asleep together and wake
/// together when one of them is pushed.
#[test]
fn joined_bodies_sleep_and_wake_together() {
    let mut world = world_with_floor();
    let first = add_cube(&mut world, Vec3::new(0.0, 0.01, 0.0));
    let second = add_cube(&mut world, Vec3::new(2.0, 0.01, 0.0));
    join(
        &mut world,
        first,
        Body::Rigid(second),
        Vec3::new(1.25, 0.25, 0.25),
        Kind::Hinge(Hinge::default()),
    );
    run(&mut world, 400);
    assert!(world.rigid_body(first).sleeping());
    assert!(world.rigid_body(second).sleeping());
    world
        .rigid_body_mut(first)
        .apply_central_impulse(Vec3::new(0.0, 300.0, 0.0));
    run(&mut world, 2);
    assert!(!world.rigid_body(first).sleeping());
    assert!(!world.rigid_body(second).sleeping());
}
