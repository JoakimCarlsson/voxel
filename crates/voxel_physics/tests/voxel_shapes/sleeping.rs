//! Sleeping of piles of voxel bodies and the counters that describe it.

use voxel_math::{Quat, Vec3};

use crate::support::{
    Lcg, SOLID_ID, add_body, collision, run, shape_of, solid_cube, world_with_floor,
};

/// Drops a pile of random blobs on the floor and returns the world with the
/// handles of its bodies.
fn dropped_pile(
    count: usize,
    seed: u32,
) -> (voxel_physics::World, Vec<voxel_physics::body::RigidHandle>) {
    let mut world = world_with_floor();
    let mut random = Lcg(seed);
    let mut bodies = Vec::new();
    for index in 0..count {
        let size = 3 + (random.next() * 8.0) as u32;
        let mut ids = vec![0_u8; (size * size * size) as usize];
        for id in &mut ids {
            if random.next() < 0.85 {
                *id = SOLID_ID;
            }
        }
        ids[0] = SOLID_ID;
        let shape = shape_of(collision([size, size, size], ids));
        let side = (count as f32).sqrt().ceil() as usize;
        let handle = add_body(
            &mut world,
            &shape,
            Vec3::new(
                (index % side) as f32 * 1.3 - 6.0,
                0.5 + random.next() * 2.0,
                (index / side) as f32 * 1.3 - 6.0,
            ),
        );
        world
            .rigid_body_mut(handle)
            .set_rotation(Quat::from_axis_angle(
                Vec3::new(random.next(), random.next() + 0.1, random.next()).normalize(),
                random.next() * 6.0,
            ));
        bodies.push(handle);
    }
    (world, bodies)
}

/// A pile of random blobs comes to rest and every island sleeps, over several
/// seeds, with few exceptions.
#[test]
fn piles_fall_asleep() {
    let mut awake = 0;
    for seed in [1_u32, 2, 3, 4] {
        let (mut world, bodies) = dropped_pile(120, seed);
        run(&mut world, 1800);
        awake += bodies
            .iter()
            .filter(|body| !world.rigid_body(**body).sleeping())
            .count();
    }
    assert!(awake <= 4, "{awake} of 480 bodies were still awake");
}

/// A body in free fall is the longest awake body, at the speed it has gained.
#[test]
fn awake_time_and_speed_are_counted() {
    let mut world = voxel_physics::World::new();
    let body = add_body(&mut world, &solid_cube(4), Vec3::new(0.0, 100.0, 0.0));
    run(&mut world, 60);
    let stats = *world.stats();
    assert!(
        (stats.longest_awake_seconds - 1.0).abs() < 0.05,
        "{}",
        stats.longest_awake_seconds
    );
    assert!(
        (stats.fastest_speed - 9.81).abs() < 0.6,
        "{}",
        stats.fastest_speed
    );
    assert_eq!(stats.awake_bodies, 1);
    assert_eq!(stats.moving_bodies, 1);
    assert_eq!(stats.long_awake_bodies, 0);
    run(&mut world, 600);
    assert_eq!(
        world.stats().long_awake_bodies,
        1,
        "awake for more than ten seconds"
    );
    let _ = body;
}

/// A sleeping body stops counting, and counts from zero when it wakes.
#[test]
fn waking_restarts_the_awake_time() {
    let mut world = world_with_floor();
    let cube = add_body(&mut world, &solid_cube(6), Vec3::new(0.0, 0.2, 0.0));
    run(&mut world, 300);
    assert!(world.rigid_body(cube).sleeping());
    assert_eq!(world.stats().awake_bodies, 0);
    assert_eq!(world.stats().longest_awake_seconds, 0.0);
    world.rigid_body_mut(cube).set_sleeping(false);
    run(&mut world, 30);
    let stats = world.stats();
    assert!(stats.longest_awake_seconds > 0.0 && stats.longest_awake_seconds < 0.6);
}

/// The largest island is the biggest group of touching awake bodies.
#[test]
fn the_largest_island_counts_touching_bodies() {
    let mut world = world_with_floor();
    for index in 0..4 {
        add_body(
            &mut world,
            &solid_cube(6),
            Vec3::new(0.0, 0.01 + 0.62 * index as f32, 0.0),
        );
    }
    add_body(&mut world, &solid_cube(6), Vec3::new(8.0, 0.3, 0.0));
    run(&mut world, 20);
    assert_eq!(world.stats().largest_island, 4);
}

/// A large island sleeps although one of its bodies keeps moving a little,
/// because its thresholds grow with its size.
#[test]
fn a_large_island_tolerates_a_little_motion() {
    let mut world = world_with_floor();
    let mut bodies = Vec::new();
    for index in 0..30 {
        bodies.push(add_body(
            &mut world,
            &solid_cube(6),
            Vec3::new((index % 6) as f32 * 0.6, 0.01, (index / 6) as f32 * 0.6),
        ));
    }
    run(&mut world, 240);
    assert!(bodies.iter().all(|body| world.rigid_body(*body).sleeping()));
}

/// A body that cannot sleep keeps its island awake.
#[test]
fn a_body_that_cannot_sleep_holds_its_island() {
    let mut world = world_with_floor();
    let lower = add_body(&mut world, &solid_cube(6), Vec3::new(0.0, 0.01, 0.0));
    let upper = add_body(&mut world, &solid_cube(6), Vec3::new(0.0, 0.62, 0.0));
    world.rigid_body_mut(upper).set_can_sleep(false);
    run(&mut world, 300);
    assert!(!world.rigid_body(lower).sleeping());
    assert!(!world.rigid_body(upper).sleeping());
    world.rigid_body_mut(upper).set_can_sleep(true);
    run(&mut world, 300);
    assert!(world.rigid_body(lower).sleeping() && world.rigid_body(upper).sleeping());
}

/// A row of touching bodies in free space, the first one drifting at `speed`,
/// and the number of bodies the step counts as moving.
fn moving_in_a_row(bodies: usize, speed: f32) -> u32 {
    let mut world = voxel_physics::World::new();
    let mut settings = *world.settings();
    settings.gravity = Vec3::ZERO;
    world.set_settings(&settings);
    let mut row = Vec::new();
    for index in 0..bodies {
        row.push(add_body(
            &mut world,
            &solid_cube(4),
            Vec3::new(index as f32 * 0.4, 0.0, 0.0),
        ));
    }
    world
        .rigid_body_mut(row[0])
        .set_linear_velocity(Vec3::new(0.0, speed, 0.0));
    world.step();
    world.stats().moving_bodies
}

/// The speed that keeps a body from resting grows with its island: 8 cm/s is
/// moving for a pair, which rests below 5 cm/s, and not for a row of twelve.
#[test]
fn the_sleep_thresholds_grow_with_the_island() {
    assert_eq!(moving_in_a_row(2, 0.08), 1);
    assert_eq!(moving_in_a_row(12, 0.08), 0);
    assert_eq!(
        moving_in_a_row(12, 0.5),
        1,
        "a body that really moves still counts"
    );
}

/// Steps a lone body drifting in free space at a speed and returns whether it
/// fell asleep within a number of steps.
fn drifts_to_sleep(speed: f32, steps: u32) -> bool {
    let mut world = voxel_physics::World::new();
    let mut settings = *world.settings();
    settings.gravity = Vec3::ZERO;
    world.set_settings(&settings);
    let body = add_body(&mut world, &solid_cube(4), Vec3::ZERO);
    world
        .rigid_body_mut(body)
        .set_linear_velocity(Vec3::new(0.0, speed, 0.0));
    run(&mut world, steps);
    world.rigid_body(body).sleeping()
}

/// A body that moves less than twice its thresholds loses energy each step and
/// comes to rest on its own; one that moves faster keeps its speed.
#[test]
fn slow_bodies_settle_and_fast_ones_do_not() {
    assert!(
        drifts_to_sleep(0.08, 120),
        "8 cm/s dies away and the body sleeps"
    );
    assert!(!drifts_to_sleep(0.5, 100), "50 cm/s is not damped at first");
}

/// A body that keeps drifting at speeds that do not slow a body that has only
/// just started to move is slowed down once it has been awake for a while, so
/// that nothing stays awake for good.
#[test]
fn bodies_that_stay_awake_are_slowed_in_the_end() {
    assert!(!drifts_to_sleep(0.6, 100), "at first 60 cm/s is left alone");
    assert!(
        drifts_to_sleep(0.6, 60 * 30),
        "after the first seconds it is not"
    );
}

/// The step names the body that moves most, where it is and how many cells it
/// holds.
#[test]
fn the_busiest_body_is_named() {
    let mut world = voxel_physics::World::new();
    let mut settings = *world.settings();
    settings.gravity = Vec3::ZERO;
    world.set_settings(&settings);
    let slow = add_body(&mut world, &solid_cube(3), Vec3::new(0.0, 0.0, 0.0));
    let fast = add_body(&mut world, &solid_cube(4), Vec3::new(10.0, 2.0, 3.0));
    world
        .rigid_body_mut(slow)
        .set_linear_velocity(Vec3::new(0.2, 0.0, 0.0));
    world
        .rigid_body_mut(fast)
        .set_linear_velocity(Vec3::new(0.0, 0.0, 1.5));
    world.step();
    let stats = world.stats();
    assert!((stats.busiest_body_speed - 1.5).abs() < 0.05);
    assert_eq!(stats.busiest_body_cells, 64);
    assert!((stats.busiest_body_position.x - 10.0).abs() < 0.01);
}

/// A body that something keeps pushing slowly never reaches its sleep
/// thresholds, and falls asleep once it has been awake for long enough that
/// the push no longer counts.
#[test]
fn a_body_pushed_slowly_is_put_to_rest_in_the_end() {
    let mut world = voxel_physics::World::new();
    let mut settings = *world.settings();
    settings.gravity = Vec3::ZERO;
    world.set_settings(&settings);
    let body = add_body(&mut world, &solid_cube(4), Vec3::ZERO);
    let mass = 64.0;
    world
        .rigid_body_mut(body)
        .set_constant_force(Vec3::new(0.0, 0.0, 0.15 * mass));
    run(&mut world, 60 * 2);
    assert!(
        !world.rigid_body(body).sleeping(),
        "pushed along for two seconds"
    );
    assert!(world.stats().moving_bodies > 0);
    run(&mut world, 60 * 3);
    assert!(world.rigid_body(body).sleeping(), "given up on after three");
}

/// A small body that spins in place, as a piece rattling on its contacts does,
/// is not kept awake by a spin that moves its surface by almost nothing.
#[test]
fn a_small_body_spinning_in_place_sleeps() {
    let mut world = voxel_physics::World::new();
    let mut settings = *world.settings();
    settings.gravity = Vec3::ZERO;
    world.set_settings(&settings);
    let body = add_body(&mut world, &solid_cube(2), Vec3::ZERO);
    world
        .rigid_body_mut(body)
        .set_angular_velocity(Vec3::new(0.0, 0.8, 0.0));
    run(&mut world, 60 * 6);
    assert!(world.rigid_body(body).sleeping());
}
