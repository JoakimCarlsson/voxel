//! Bodies of voxels in a stepped world: resting, stacking, separating,
//! continuous collision, debris and determinism.

use voxel_math::{Basis, Quat, Transform, Vec3};
use voxel_physics::World;
use voxel_physics::body::RigidHandle;

use crate::support::{
    Lcg, SOLID_ID, add_body, collision, run, shape_of, solid_cube, world_with_floor,
};

/// The height of a body's origin, the corner of its grid.
fn height(world: &World, handle: RigidHandle) -> f32 {
    world.rigid_body(handle).position().y
}

/// A cube dropped on a voxel floor comes to rest on its surface and sleeps.
#[test]
fn a_cube_rests_on_the_floor_and_sleeps() {
    let mut world = world_with_floor();
    let cube = add_body(&mut world, &solid_cube(10), Vec3::new(0.0, 0.5, 0.0));
    run(&mut world, 300);
    assert!(
        height(&world, cube).abs() < 0.01,
        "rests at {}",
        height(&world, cube)
    );
    assert!(world.rigid_body(cube).sleeping());
}

/// A cube tipped on a corner falls over and settles flat.
#[test]
fn a_tipped_cube_settles_flat() {
    let mut world = world_with_floor();
    let cube = add_body(&mut world, &solid_cube(10), Vec3::new(0.0, 0.8, 0.0));
    world
        .rigid_body_mut(cube)
        .set_rotation(Quat::from_axis_angle(
            Vec3::new(1.0, 0.0, 1.0).normalize(),
            0.7,
        ));
    run(&mut world, 600);
    assert!(world.rigid_body(cube).sleeping());
    let rotation = world.rigid_body(cube).rotation();
    assert!(rotation.w.abs() > 0.999, "lies flat, got {rotation:?}");
}

/// Five cubes stacked on the floor stay in a stack, each about one cube above
/// the last, and sleep.
#[test]
fn a_stack_stays_up() {
    let mut world = world_with_floor();
    let cubes: Vec<_> = (0..5)
        .map(|index| {
            add_body(
                &mut world,
                &solid_cube(8),
                Vec3::new(0.0, 0.01 + 0.82 * index as f32, 0.0),
            )
        })
        .collect();
    run(&mut world, 600);
    for (index, cube) in cubes.iter().enumerate() {
        let expected = 0.8 * index as f32;
        assert!(
            (height(&world, *cube) - expected).abs() < 0.02,
            "cube {index} at {} not {expected}",
            height(&world, *cube)
        );
        assert!(world.rigid_body(*cube).sleeping());
    }
}

/// Two cubes that start half inside each other are pushed apart until they
/// touch, however far they overlap.
#[test]
fn overlapping_cubes_separate() {
    for overlap in [0.1_f32, 0.5, 0.9] {
        let mut world = world_with_floor();
        let first = add_body(&mut world, &solid_cube(8), Vec3::ZERO);
        let second = add_body(
            &mut world,
            &solid_cube(8),
            Vec3::new(0.8 * (1.0 - overlap), 0.0, 0.0),
        );
        run(&mut world, 200);
        let gap = world.rigid_body(second).position().x - world.rigid_body(first).position().x;
        assert!(gap > 0.79, "overlap {overlap}: left {gap} apart");
    }
}

/// A plain box rests on a voxel floor.
#[test]
fn a_box_rests_on_voxels() {
    let mut world = world_with_floor();
    let boxed = add_body(
        &mut world,
        &voxel_physics::shape::Cuboid::default(),
        Vec3::new(0.0, 1.0, 0.0),
    );
    run(&mut world, 300);
    assert!((height(&world, boxed) - 0.5).abs() < 0.01);
    assert!(world.rigid_body(boxed).sleeping());
}

/// A hollow shape keeps its mass in its cells: a shell weighs less than the
/// block of its bounds.
#[test]
fn a_shell_weighs_less_than_its_bounds() {
    let mut world = World::new();
    let shell = add_body(
        &mut world,
        &crate::support::hollow_room([10, 10, 10]),
        Vec3::ZERO,
    );
    let block = add_body(&mut world, &solid_cube(10), Vec3::new(5.0, 0.0, 0.0));
    world.step();
    let shell_mass = world.rigid_body(shell).mass();
    let block_mass = world.rigid_body(block).mass();
    let ratio = shell_mass / block_mass;
    assert!(
        (ratio - 0.784).abs() < 0.01,
        "a shell with walls of two cells weighs 784 of 1000 cells, got {ratio}"
    );
}

/// A body thrown fast at a thin wall of voxels does not pass through it and
/// comes to rest against it instead of hovering out of reach of any contact.
#[test]
fn a_fast_body_stops_at_a_thin_wall() {
    let mut world = world_with_floor();
    let wall = world.create_static_body();
    let thin = shape_of(collision([60, 30, 2], vec![SOLID_ID; 60 * 30 * 2]));
    let body = world.static_body_mut(wall);
    body.set_transform(&Transform::new(Basis::IDENTITY, Vec3::new(-3.0, 0.0, 2.0)));
    body.add_box(&thin);
    let ball = add_body(&mut world, &solid_cube(6), Vec3::new(0.0, 1.0, -2.0));
    {
        let body = world.rigid_body_mut(ball);
        body.set_linear_velocity(Vec3::new(0.0, 0.0, 40.0));
        body.set_gravity_scale(1.0);
    }
    run(&mut world, 240);
    let z = world.rigid_body(ball).position().z;
    assert!(z < 2.0, "stayed in front of the wall, got z {z}");
    assert!(world.rigid_body(ball).sleeping(), "came to rest against it");
    assert!(world.rigid_body(ball).linear_velocity().length() < 0.1);
}

/// Two thin slabs, two cells thick, thrown face first at each other faster
/// than either is thick per step, meet and stay on their own sides instead of
/// passing through each other between two steps.
#[test]
fn fast_thin_slabs_do_not_pass_through_each_other() {
    for speed in [10.0_f32, 20.0, 30.0] {
        let mut world = World::new();
        world.set_gravity(Vec3::new(0.0, 0.0, 0.0));
        let slab = shape_of(collision([20, 20, 2], vec![SOLID_ID; 20 * 20 * 2]));
        let near = add_body(&mut world, &slab, Vec3::new(0.0, 0.0, -2.0));
        let far = add_body(&mut world, &slab, Vec3::new(0.0, 0.0, 2.0));
        world
            .rigid_body_mut(near)
            .set_linear_velocity(Vec3::new(0.0, 0.0, speed));
        world
            .rigid_body_mut(far)
            .set_linear_velocity(Vec3::new(0.0, 0.0, -speed));
        for _ in 0..60 {
            world.step();
            let gap = world.rigid_body(far).position().z - world.rigid_body(near).position().z;
            assert!(
                gap > 0.15,
                "at {speed} m/s the slabs overlap, {gap} apart for 0.2 thick"
            );
        }
    }
}

/// Thin slabs spinning fast enough that their edges sweep several cells a
/// step, drifting into a static wall two cells thick, never cut into it: the
/// continuous phase sweeps them along their turn as well as their travel.
#[test]
fn spinning_slabs_do_not_cut_into_a_thin_wall() {
    let mut world = World::new();
    world.set_gravity(Vec3::new(0.0, 0.0, 0.0));
    let wall = world.create_static_body();
    let thin = shape_of(collision([2, 60, 100], vec![SOLID_ID; 2 * 60 * 100]));
    let body = world.static_body_mut(wall);
    body.set_transform(&Transform::new(Basis::IDENTITY, Vec3::new(0.0, 0.0, -5.0)));
    body.add_box(&thin);
    let slab = shape_of(collision([20, 2, 20], vec![SOLID_ID; 20 * 2 * 20]));
    let slabs: Vec<_> = (0..6)
        .map(|index| {
            let handle = add_body(
                &mut world,
                &slab,
                Vec3::new(-2.5, 1.0 + index as f32 * 0.7, -4.0 + index as f32 * 1.5),
            );
            let body = world.rigid_body_mut(handle);
            body.set_linear_velocity(Vec3::new(3.0, 0.0, 0.0));
            body.set_angular_velocity(Vec3::new(0.0, 0.0, 20.0 + 5.0 * index as f32));
            handle
        })
        .collect();
    for _ in 0..120 {
        world.step();
        for &handle in &slabs {
            let body = world.rigid_body(handle);
            let to_world = body.transform().compose(&body.boxes()[0].transform);
            let voxels = body.boxes()[0].voxels.as_ref().expect("voxel slab");
            for z in 0..20 {
                for x in 0..20 {
                    for y in 0..2 {
                        let point = to_world.transform_point(voxels.cell_center(x, y, z));
                        assert!(
                            !(point.x > 0.04 && point.x < 0.16 && point.z.abs() < 4.9),
                            "a slab cut into the wall at {point:?}"
                        );
                    }
                }
            }
        }
    }
}

/// Debris collides with the floor and with no other rigid body, debris or
/// not: a cloud of crumbs costs contacts against the world
/// alone.
#[test]
fn debris_collides_with_the_world_alone() {
    let mut world = world_with_floor();
    let small = solid_cube(3);
    let first = add_body(&mut world, &small, Vec3::new(0.0, 0.0, 0.0));
    let second = add_body(&mut world, &small, Vec3::new(0.1, 0.0, 0.0));
    world.rigid_body_mut(first).set_debris(true);
    world.rigid_body_mut(second).set_debris(true);
    run(&mut world, 120);
    let apart = world.rigid_body(second).position().x - world.rigid_body(first).position().x;
    assert!(
        (apart - 0.1).abs() < 0.01,
        "debris passed through, {apart} apart"
    );
    assert!(
        height(&world, first).abs() < 0.01,
        "still rests on the floor"
    );

    let mut world = world_with_floor();
    let first = add_body(&mut world, &small, Vec3::new(0.0, 0.0, 0.0));
    let second = add_body(&mut world, &small, Vec3::new(0.1, 0.0, 0.0));
    world.rigid_body_mut(first).set_debris(true);
    run(&mut world, 120);
    let apart = world.rigid_body(second).position().x - world.rigid_body(first).position().x;
    assert!(
        (apart - 0.1).abs() < 0.01,
        "debris pushed a plain body, {apart} apart"
    );
    assert!(
        height(&world, first).abs() < 0.01 && height(&world, second).abs() < 0.01,
        "both rest on the floor"
    );
}

/// The flag is reported with the rest of a body's state.
#[test]
fn the_debris_flag_is_part_of_the_state() {
    let mut world = World::new();
    let body = add_body(&mut world, &solid_cube(3), Vec3::ZERO);
    assert!(!world.rigid_body(body).debris());
    world.rigid_body_mut(body).set_debris(true);
    assert!(world.rigid_body(body).debris());
    let state = world.rigid_state(body).expect("the body is live");
    assert_ne!(state.flags & voxel_physics::body::FLAG_DEBRIS, 0);
}

/// Destroying bodies that touch leaves no contact behind.
#[test]
fn destroying_bodies_frees_their_contacts() {
    let mut world = world_with_floor();
    let cubes: Vec<_> = (0..4)
        .map(|index| {
            add_body(
                &mut world,
                &solid_cube(6),
                Vec3::new(0.0, 0.01 + 0.62 * index as f32, 0.0),
            )
        })
        .collect();
    run(&mut world, 60);
    assert!(world.stats().touching_contacts > 0);
    for cube in cubes {
        world.destroy_rigid_body(cube).expect("the body is live");
    }
    run(&mut world, 3);
    assert_eq!(world.stats().touching_contacts, 0);
    assert_eq!(world.stats().contact_points, 0);
}

/// Builds the same random pile on a world with a number of worker threads and
/// returns every body's pose after stepping it.
fn pile_poses(threads: u32) -> Vec<(Vec3, Quat)> {
    let mut world = world_with_floor();
    let mut settings = *world.settings();
    settings.worker_threads = threads;
    world.set_settings(&settings);
    let mut random = Lcg(11);
    let mut bodies = Vec::new();
    for index in 0..60 {
        let size = 3 + (random.next() * 5.0) as u32;
        let mut ids = vec![0_u8; (size * size * size) as usize];
        for id in &mut ids {
            if random.next() < 0.85 {
                *id = SOLID_ID;
            }
        }
        ids[0] = SOLID_ID;
        let shape = shape_of(collision([size, size, size], ids));
        let handle = add_body(
            &mut world,
            &shape,
            Vec3::new(
                (index % 8) as f32 * 0.9 - 3.0,
                0.4 + random.next(),
                (index / 8) as f32 * 0.9 - 3.0,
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
    run(&mut world, 240);
    bodies
        .iter()
        .map(|handle| {
            (
                world.rigid_body(*handle).position(),
                world.rigid_body(*handle).rotation(),
            )
        })
        .collect()
}

/// A step gives the same bits whatever the number of worker threads.
#[test]
fn the_result_does_not_depend_on_the_thread_count() {
    let single = pile_poses(1);
    let several = pile_poses(4);
    assert_eq!(single, several);
}

/// Small bodies that fall fast onto the floor are caught by the continuous
/// phase and still end up touching it, not held out of reach of any contact
/// where gravity piles up speed they never use.
#[test]
fn fast_falling_bodies_reach_the_floor() {
    for size in [2_u32, 3, 4] {
        let mut world = world_with_floor();
        let mut bodies = Vec::new();
        for index in 0..8 {
            bodies.push(add_body(
                &mut world,
                &solid_cube(size),
                Vec3::new(index as f32 * 0.7, 3.0 + 0.3 * index as f32, 0.0),
            ));
        }
        run(&mut world, 360);
        for body in bodies {
            assert!(
                world.rigid_body(body).sleeping(),
                "size {size}: still moving at {}",
                world.rigid_body(body).position().y
            );
            assert!(
                height(&world, body).abs() < 0.02,
                "size {size}: rests at {}",
                height(&world, body)
            );
        }
    }
}

/// A heavy slab dropped flat onto a small crumb lying on the floor never
/// crushes through it, and comes to rest on top of it: contacts between
/// bodies of very different masses see the light one no more than a few times
/// lighter.
#[test]
fn a_heavy_slab_does_not_crush_through_a_crumb() {
    for speed in [5.0_f32, 20.0, 40.0] {
        let mut world = world_with_floor();
        let crumb = add_body(
            &mut world,
            &shape_of(collision([4, 2, 4], vec![SOLID_ID; 32])),
            Vec3::new(0.0, 0.001, 0.0),
        );
        let slab = add_body(
            &mut world,
            &shape_of(collision([36, 2, 30], vec![SOLID_ID; 36 * 2 * 30])),
            Vec3::new(-1.5, 0.6, -1.2),
        );
        world
            .rigid_body_mut(slab)
            .set_linear_velocity(Vec3::new(0.0, -speed, 0.0));
        for _ in 0..240 {
            world.step();
            let gap = height(&world, slab) - height(&world, crumb);
            assert!(
                gap > 0.05,
                "at {speed} m/s the slab sank to {gap} above the crumb, 0.2 tall"
            );
        }
        let gap = height(&world, slab) - height(&world, crumb);
        assert!(
            (gap - 0.2).abs() < 0.03,
            "at {speed} m/s the slab rests {gap} above the crumb, not 0.2"
        );
    }
}

/// Grids whose cells are all solid collide as their boxes, and a cube of them
/// stacked on another rests on it at the height of its box.
#[test]
fn solid_grids_stack_as_boxes() {
    let mut world = world_with_floor();
    let lower = add_body(&mut world, &solid_cube(4), Vec3::new(0.0, 0.001, 0.0));
    let upper = add_body(&mut world, &solid_cube(4), Vec3::new(0.05, 0.5, 0.05));
    run(&mut world, 240);
    let gap = height(&world, upper) - height(&world, lower);
    assert!(
        (gap - 0.4).abs() < 0.02,
        "the upper cube rests {gap} above the lower, not 0.4"
    );
    assert!(world.rigid_body(upper).sleeping(), "the stack sleeps");
}
