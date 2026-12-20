//! Voxel bodies in the stage's physics: their shapes, debris and the removal
//! of bodies that fall out of the world.

use voxel_grid::{CellBox, Coord, Dims, MaterialType, material_band_first};
use voxel_math::{Basis, Transform, Vec3};
use voxel_physics::body::RigidHandle;
use voxel_scene::BodyKind;
use voxel_slot::Handle;
use voxel_stage::{LOWEST_BODY_HEIGHT, Stage, VoxelBodyConfig, WaterColumn, WaterField};

/// Creates a filled voxel body at a position and returns its handle.
fn filled_body(
    stage: &mut Stage,
    dims: Dims,
    kind: BodyKind,
    anchor_below: i32,
    at: Vec3,
    material: MaterialType,
) -> Handle {
    let body = stage
        .create_voxel_body_at(
            VoxelBodyConfig {
                dims,
                kind,
                anchor_below,
                anchor_sides: false,
            },
            Transform::new(Basis::IDENTITY, at),
        )
        .expect("the body is created");
    let grid = stage.voxel_body(body).expect("the body is live").grid;
    stage
        .voxel_grid_mut(grid)
        .expect("the grid is live")
        .fill(
            CellBox {
                min: Coord { x: 0, y: 0, z: 0 },
                max: Coord {
                    x: dims.x - 1,
                    y: dims.y - 1,
                    z: dims.z - 1,
                },
            },
            material_band_first(material),
        )
        .expect("the cells are filled");
    body
}

/// The physics handle of the rigid body of a voxel body.
fn rigid_of(stage: &Stage, body: Handle) -> RigidHandle {
    let rigid = stage
        .voxel_body_rigid_body(body)
        .expect("the body is dynamic");
    RigidHandle::new(rigid.index, rigid.generation)
}

/// Steps the stage's physics a number of times.
fn run(stage: &mut Stage, steps: u32) {
    for _ in 0..steps {
        stage.step_physics().expect("the step succeeds");
    }
}

/// A voxel body is one voxel shape in the physics world, with the mass of its
/// cells, and editing the grid rebuilds it.
#[test]
fn a_voxel_body_is_one_voxel_shape() {
    let mut stage = Stage::new();
    let dims = Dims { x: 4, y: 4, z: 4 };
    let body = filled_body(
        &mut stage,
        dims,
        BodyKind::Dynamic,
        -1,
        Vec3::new(0.0, 5.0, 0.0),
        MaterialType::Wood,
    );
    run(&mut stage, 1);
    let rigid = stage.physics().rigid_body(rigid_of(&stage, body));
    assert_eq!(rigid.shape_count(), 1);
    let voxels = rigid.boxes()[0].voxels.as_ref().expect("a voxel shape");
    assert_eq!(voxels.solid_count(), 64);
    assert!(
        rigid.mass() > 30.0,
        "a wooden cube of 64 cells weighs {}",
        rigid.mass()
    );

    let grid = stage.voxel_body(body).expect("live").grid;
    stage
        .voxel_grid_mut(grid)
        .expect("live")
        .set(Coord { x: 1, y: 1, z: 1 }, 0)
        .expect("in range");
    run(&mut stage, 1);
    let rigid = stage.physics().rigid_body(rigid_of(&stage, body));
    let voxels = rigid.boxes()[0].voxels.as_ref().expect("a voxel shape");
    assert_eq!(voxels.solid_count(), 63);
}

/// A static voxel body is a voxel shape of a static body, so a dynamic body
/// rests on it, with destruction off so that the landing does not break it.
#[test]
fn a_static_voxel_body_holds_a_dynamic_one() {
    let mut stage = Stage::new();
    stage.destruction_settings_mut().enabled = false;
    filled_body(
        &mut stage,
        Dims {
            x: 100,
            y: 4,
            z: 100,
        },
        BodyKind::Static,
        -1,
        Vec3::new(-5.0, -0.4, -5.0),
        MaterialType::Rock,
    );
    let cube = filled_body(
        &mut stage,
        Dims { x: 6, y: 6, z: 6 },
        BodyKind::Dynamic,
        -1,
        Vec3::new(0.0, 1.0, 0.0),
        MaterialType::Wood,
    );
    run(&mut stage, 300);
    let rigid = stage.physics().rigid_body(rigid_of(&stage, cube));
    assert!(
        rigid.position().y.abs() < 0.02,
        "rests at {}",
        rigid.position().y
    );
    assert!(rigid.sleeping());
}

/// A hole carved in a static voxel body wakes what rests on the cells that
/// went, which falls through, and leaves asleep what rests far from them.
#[test]
fn a_hole_wakes_only_what_rests_near_it() {
    let mut stage = Stage::new();
    filled_body(
        &mut stage,
        Dims {
            x: 100,
            y: 4,
            z: 100,
        },
        BodyKind::Static,
        3,
        Vec3::new(-5.0, -0.4, -5.0),
        MaterialType::Plaster,
    );
    let mut cube = |x: f32| {
        filled_body(
            &mut stage,
            Dims { x: 6, y: 6, z: 6 },
            BodyKind::Dynamic,
            -1,
            Vec3::new(x, 0.005, x),
            MaterialType::Rock,
        )
    };
    let near = cube(-3.0);
    let far = cube(3.0);
    run(&mut stage, 300);
    for body in [near, far] {
        let rigid = stage.physics().rigid_body(rigid_of(&stage, body));
        assert!(rigid.sleeping());
        assert!(
            rigid.position().y.abs() < 0.03,
            "rests at {}",
            rigid.position().y
        );
    }
    let rested = stage.physics().rigid_body(rigid_of(&stage, far)).position();
    for across in 0..8_u8 {
        for along in 0..8_u8 {
            let x = -3.2 + f32::from(across) * 0.14;
            let z = -3.2 + f32::from(along) * 0.14;
            stage.make_hole(Vec3::new(x, -0.2, z), 0.18, 0.0, 0.0);
        }
    }
    for _ in 0..90 {
        run(&mut stage, 1);
        let rigid = stage.physics().rigid_body(rigid_of(&stage, far));
        assert!(rigid.sleeping(), "the far body stays asleep");
    }
    assert_eq!(stage.destruction_stats().bodies_created, 0);
    let fallen = stage
        .physics()
        .rigid_body(rigid_of(&stage, near))
        .position();
    assert!(fallen.y < -1.0, "fell to {}", fallen.y);
    let stayed = stage.physics().rigid_body(rigid_of(&stage, far)).position();
    assert!((stayed - rested).length() < 1e-6);
}

/// A body the game made is never debris, however small.
#[test]
fn authored_bodies_are_not_debris() {
    let mut stage = Stage::new();
    let body = filled_body(
        &mut stage,
        Dims { x: 3, y: 3, z: 3 },
        BodyKind::Dynamic,
        -1,
        Vec3::new(0.0, 5.0, 0.0),
        MaterialType::Wood,
    );
    run(&mut stage, 2);
    assert!(!stage.physics().rigid_body(rigid_of(&stage, body)).debris());
}

/// Small pieces that destruction breaks off a wall are debris; the body that
/// hit the wall is not.
#[test]
fn small_fragments_are_debris() {
    let mut stage = Stage::new();
    filled_body(
        &mut stage,
        Dims {
            x: 120,
            y: 4,
            z: 120,
        },
        BodyKind::Static,
        -1,
        Vec3::new(-6.0, -0.4, -6.0),
        MaterialType::Rock,
    );
    filled_body(
        &mut stage,
        Dims { x: 50, y: 30, z: 4 },
        BodyKind::Static,
        1,
        Vec3::new(-2.5, 0.0, 2.0),
        MaterialType::Brick,
    );
    let ball = filled_body(
        &mut stage,
        Dims { x: 8, y: 8, z: 8 },
        BodyKind::Dynamic,
        -1,
        Vec3::new(-0.4, 0.8, -3.0),
        MaterialType::HeavyMetal,
    );
    let ball_rigid = rigid_of(&stage, ball);
    stage
        .physics_mut()
        .rigid_body_mut(ball_rigid)
        .set_linear_velocity(Vec3::new(0.0, 2.0, 22.0));
    let mut created = 0;
    for _ in 0..180 {
        run(&mut stage, 1);
        created += stage.destruction_stats().bodies_created;
    }
    assert!(created > 0, "the wall broke");
    assert!(!stage.physics().rigid_body(ball_rigid).debris());
    let world = stage.physics();
    let debris = world
        .rigid_bodies()
        .iter()
        .filter(|handle| world.rigid_body(**handle).debris())
        .count();
    assert!(debris > 0, "small pieces broke off");
    for handle in world.rigid_bodies() {
        let body = world.rigid_body(*handle);
        if body.debris() {
            let voxels = body.boxes()[0].voxels.as_ref().expect("a voxel shape");
            assert!(voxels.solid_count() <= 50 && voxels.dims().iter().all(|n| *n <= 7));
        }
    }
}

/// Drops a heavy ball on a static block whose top four layers are a roof over
/// a hollow, joined to nothing but the sides of the grid, slowly enough that
/// its energy crushes a small part of the roof, and returns how many bodies
/// destruction made and the most cells any dynamic body other than the ball
/// held while the roof was hit.
fn hit_undercut_roof(anchor_sides: bool) -> (u32, usize) {
    let mut stage = Stage::new();
    let dims = Dims {
        x: 20,
        y: 12,
        z: 20,
    };
    let ground = stage
        .create_voxel_body_at(
            VoxelBodyConfig {
                dims,
                kind: BodyKind::Static,
                anchor_below: 0,
                anchor_sides,
            },
            Transform::new(Basis::IDENTITY, Vec3::ZERO),
        )
        .expect("the body is created");
    let grid = stage.voxel_body(ground).expect("the body is live").grid;
    let brick = material_band_first(MaterialType::Brick);
    for (low, high) in [(0, 1), (8, 11)] {
        stage
            .voxel_grid_mut(grid)
            .expect("the grid is live")
            .fill(
                CellBox {
                    min: Coord { x: 0, y: low, z: 0 },
                    max: Coord {
                        x: 19,
                        y: high,
                        z: 19,
                    },
                },
                brick,
            )
            .expect("the cells are filled");
    }
    let ball = filled_body(
        &mut stage,
        Dims { x: 8, y: 8, z: 8 },
        BodyKind::Dynamic,
        -1,
        Vec3::new(0.6, 6.0, 0.6),
        MaterialType::HeavyMetal,
    );
    let ball_rigid = rigid_of(&stage, ball);
    stage
        .physics_mut()
        .rigid_body_mut(ball_rigid)
        .set_linear_velocity(Vec3::new(0.0, -6.0, 0.0));
    let mut created = 0;
    let mut largest = 0;
    for _ in 0..60 {
        run(&mut stage, 1);
        created += stage.destruction_stats().bodies_created;
        for body in stage.voxel_bodies() {
            if *body == ball || stage.voxel_body_kind(*body) != Some(BodyKind::Dynamic) {
                continue;
            }
            let cells = stage
                .voxel_body_grid(*body)
                .and_then(|handle| stage.voxel_grid(handle))
                .map_or(0, |grid| {
                    grid.cells().iter().filter(|cell| **cell != 0).count()
                });
            largest = largest.max(cells);
        }
    }
    (created, largest)
}

/// An undercut roof that reaches the sides of a static body falls as one
/// piece when the body is anchored below only.
#[test]
fn an_undercut_roof_falls_without_side_anchors() {
    let (created, largest) = hit_undercut_roof(false);
    assert!(created > 0, "the roof broke");
    assert!(largest >= 500, "the roof fell as {largest} cells");
}

/// The same roof stays in place when the body is held at its sides: only the
/// chunks the impact broke out move.
#[test]
fn an_undercut_roof_holds_with_side_anchors() {
    let (created, largest) = hit_undercut_roof(true);
    assert!(created > 0, "the roof broke");
    assert!(largest < 1000, "a piece of {largest} cells came loose");
}

/// A blow struck inside a static wall breaks it there with nothing touching
/// it, a blow struck in the air breaks nothing, and what the wall sheds is
/// made of the wall's own voxels. What a blow breaks comes away three steps
/// after the step that took the blow.
#[test]
fn a_blow_breaks_a_body_nothing_touches() {
    let mut stage = Stage::new();
    let wall = filled_body(
        &mut stage,
        Dims { x: 40, y: 30, z: 6 },
        BodyKind::Static,
        0,
        Vec3::ZERO,
        MaterialType::Brick,
    );
    let grid = stage.voxel_body(wall).expect("the wall is live").grid;
    let solid = |stage: &Stage| {
        stage
            .voxel_grid(grid)
            .expect("the grid is live")
            .cells()
            .iter()
            .filter(|cell| **cell != 0)
            .count()
    };
    let whole = solid(&stage);
    run(&mut stage, 10);
    stage.strike_voxels(
        Vec3::new(2.0, 9.0, 0.3),
        Vec3::new(0.0, 0.0, 1.0),
        4000.0,
        12.0,
    );
    run(&mut stage, 4);
    assert_eq!(stage.destruction_stats().failed_voxels, 0);
    assert_eq!(solid(&stage), whole);

    stage.strike_voxels(
        Vec3::new(2.0, 1.5, 0.3),
        Vec3::new(0.0, 0.0, 1.0),
        4000.0,
        12.0,
    );
    run(&mut stage, 4);
    let stats = stage.destruction_stats();
    assert!(
        stats.failed_voxels > 50,
        "{} voxels failed",
        stats.failed_voxels
    );
    assert!(stats.bodies_created > 0);
    assert!(solid(&stage) < whole);
    run(&mut stage, 1);
    assert_eq!(stage.destruction_stats().failed_voxels, 0);
}

/// A hole carved in a static wall takes out a ragged ball of it with nothing
/// touching it: soft radii leave brick alone, the medium radius removes it,
/// and what comes away is several chunks that start at rest, the lighter
/// ones spinning. What a hole carves comes away three steps after the step
/// that took the hole.
#[test]
fn a_hole_carves_a_wall_into_spinning_chunks() {
    let mut stage = Stage::new();
    let wall = filled_body(
        &mut stage,
        Dims {
            x: 60,
            y: 40,
            z: 12,
        },
        BodyKind::Static,
        0,
        Vec3::ZERO,
        MaterialType::Brick,
    );
    let grid = stage.voxel_body(wall).expect("the wall is live").grid;
    let solid = |stage: &Stage| {
        stage
            .voxel_grid(grid)
            .expect("the grid is live")
            .cells()
            .iter()
            .filter(|cell| **cell != 0)
            .count()
    };
    let whole = solid(&stage);
    let middle = Vec3::new(3.0, 2.0, 0.6);
    stage.make_hole(middle, 1.5, 0.0, 0.0);
    run(&mut stage, 4);
    assert_eq!(stage.destruction_stats().failed_voxels, 0);
    assert_eq!(solid(&stage), whole);

    stage.make_hole(middle + Vec3::new(0.0, 30.0, 0.0), 1.5, 1.5, 0.0);
    run(&mut stage, 4);
    assert_eq!(solid(&stage), whole);

    stage.make_hole(middle, 1.5, 1.2, 0.0);
    run(&mut stage, 4);
    let stats = *stage.destruction_stats();
    assert!(stats.failed_voxels > 2000, "{}", stats.failed_voxels);
    assert!(stats.bodies_created >= 3, "{}", stats.bodies_created);
    assert!(solid(&stage) <= whole - stats.failed_voxels as usize);
    assert!(solid(&stage) + 50 > whole - stats.failed_voxels as usize);
    assert_eq!(stage.voxel_body_kind(wall), Some(BodyKind::Static));
    let mut chunks = 0;
    let mut debris = 0;
    let mut spinning = 0;
    for split in stage.voxel_body_splits() {
        if split.retained_source != 0 {
            continue;
        }
        chunks += 1;
        let piece = stage.voxel_body(split.body).expect("the piece is live");
        let cells = stage
            .voxel_grid(piece.grid)
            .expect("the piece has a grid")
            .cells()
            .iter()
            .filter(|cell| **cell != 0)
            .count();
        debris += cells;
        let rigid = stage.physics().rigid_body(rigid_of(&stage, split.body));
        assert!(rigid.linear_velocity().length() < 1e-6);
        let spin = rigid.angular_velocity().length();
        if cells as f32 * 1.9 < 1000.0 {
            spinning += 1;
            assert!((spin - 0.5).abs() < 1e-4, "{spin}");
        } else {
            assert!(spin < 1e-6, "{spin}");
        }
    }
    assert!(spinning > 0);
    assert_eq!(chunks, stats.bodies_created);
    assert!(debris > 0);
    assert!(debris < stats.failed_voxels as usize, "the rim is dust");
    run(&mut stage, 30);
}

/// A hole leaves rock alone whatever its radii.
#[test]
fn a_hole_never_removes_rock() {
    let mut stage = Stage::new();
    filled_body(
        &mut stage,
        Dims {
            x: 20,
            y: 20,
            z: 20,
        },
        BodyKind::Static,
        0,
        Vec3::ZERO,
        MaterialType::Rock,
    );
    stage.make_hole(Vec3::new(1.0, 1.0, 1.0), 2.0, 2.0, 2.0);
    run(&mut stage, 1);
    assert_eq!(stage.destruction_stats().failed_voxels, 0);
    assert_eq!(stage.destruction_stats().bodies_created, 0);
}

/// A dynamic body that falls below the lowest height is queued for destruction
/// and one above it is not.
#[test]
fn bodies_that_fall_out_of_the_world_are_removed() {
    let mut stage = Stage::new();
    let dims = Dims { x: 3, y: 3, z: 3 };
    let lost = filled_body(
        &mut stage,
        dims,
        BodyKind::Dynamic,
        -1,
        Vec3::new(0.0, LOWEST_BODY_HEIGHT - 50.0, 0.0),
        MaterialType::Wood,
    );
    let kept = filled_body(
        &mut stage,
        dims,
        BodyKind::Dynamic,
        -1,
        Vec3::new(5.0, 10.0, 0.0),
        MaterialType::Wood,
    );
    run(&mut stage, 2);
    assert!(stage.is_destroy_queued(stage.voxel_body_entity(lost)));
    assert!(!stage.is_destroy_queued(stage.voxel_body_entity(kept)));
}

/// A body lighter than water rises to float at the surface of still water
/// and one heavier than water sinks to the bed.
#[test]
fn wood_floats_and_rock_sinks_in_water() {
    let mut stage = Stage::new();
    let floor = filled_body(
        &mut stage,
        Dims { x: 60, y: 4, z: 60 },
        BodyKind::Static,
        0,
        Vec3::new(-3.0, -3.4, -3.0),
        MaterialType::Rock,
    );
    assert!(stage.voxel_body(floor).is_some());
    stage
        .water_mut()
        .set_backdrop([-8.0, -8.0], 1.0, [17, 17], |_, _| {
            WaterColumn::filled(-3.0, 0.0)
        });
    let dims = Dims { x: 4, y: 4, z: 4 };
    let wood = filled_body(
        &mut stage,
        dims,
        BodyKind::Dynamic,
        -1,
        Vec3::new(-1.5, -1.5, 0.0),
        MaterialType::Wood,
    );
    let rock = filled_body(
        &mut stage,
        dims,
        BodyKind::Dynamic,
        -1,
        Vec3::new(1.5, -1.5, 0.0),
        MaterialType::Rock,
    );
    run(&mut stage, 600);
    let height = |stage: &Stage, body: Handle| {
        let rigid = stage
            .voxel_body_rigid_body(body)
            .and_then(|handle| stage.rigid_body(handle))
            .expect("the body is dynamic");
        rigid.world_center_of_mass().y
    };
    let floating = height(&stage, wood);
    assert!((-0.25..0.2).contains(&floating), "wood at {floating}");
    let sunk = height(&stage, rock);
    assert!((-2.9..-2.6).contains(&sunk), "rock at {sunk}");
}

/// A stage with a pool of simulated water three metres deep, its surface at
/// height zero, over a rock floor.
fn pool() -> Stage {
    let mut stage = Stage::new();
    filled_body(
        &mut stage,
        Dims { x: 80, y: 4, z: 80 },
        BodyKind::Static,
        0,
        Vec3::new(-4.0, -3.4, -4.0),
        MaterialType::Rock,
    );
    stage
        .water_mut()
        .set_field(Some(WaterField::new([0.0, 0.0], 0.4, [64, 64], |_, _| {
            WaterColumn::filled(-3.0, 0.0)
        })));
    stage
}

/// Bodies far lighter than water, of several shapes, dropped onto it tumbling,
/// come to rest on the surface without being thrown back into the air.
#[test]
fn leaves_settle_on_water_without_bouncing() {
    let shapes = [
        [2, 1, 2],
        [1, 1, 1],
        [3, 3, 3],
        [6, 3, 5],
        [8, 2, 2],
        [2, 7, 3],
    ];
    for (turn, shape) in shapes.into_iter().enumerate() {
        let mut stage = pool();
        let leaf = filled_body(
            &mut stage,
            Dims {
                x: shape[0],
                y: shape[1],
                z: shape[2],
            },
            BodyKind::Dynamic,
            -1,
            Vec3::new(0.0, 2.5, 0.0),
            MaterialType::Foliage,
        );
        let handle = stage
            .voxel_body_rigid_body(leaf)
            .expect("the leaf is dynamic");
        if let Some(rigid) = stage.rigid_body_mut(handle) {
            rigid.set_angular_velocity(Vec3::new(3.0, 1.0 + turn as f32, -2.0));
            rigid.set_linear_velocity(Vec3::new(1.5, -4.0, 0.5));
        }
        let mut touched = false;
        let mut highest_after = f32::MIN;
        let mut late_speed = 0.0_f32;
        for step in 0..600 {
            run(&mut stage, 1);
            let rigid = stage.rigid_body(handle).expect("the leaf is live");
            let height = rigid.world_center_of_mass().y;
            touched |= height < 0.1;
            if touched {
                highest_after = highest_after.max(height);
            }
            if step > 400 {
                late_speed = late_speed.max(rigid.linear_velocity().length());
            }
        }
        assert!(touched, "{shape:?} reached the water");
        assert!(highest_after < 0.45, "{shape:?} rose to {highest_after}");
        assert!(late_speed < 0.3, "{shape:?} still moves at {late_speed}");
    }
}

/// A rock dropped into still water raises waves that travel away from it.
#[test]
fn a_body_landing_in_water_makes_waves() {
    let mut stage = pool();
    let rock = filled_body(
        &mut stage,
        Dims { x: 4, y: 4, z: 4 },
        BodyKind::Dynamic,
        -1,
        Vec3::new(-0.2, 2.0, -0.2),
        MaterialType::Rock,
    );
    assert!(stage.voxel_body(rock).is_some());
    let mut largest = 0.0_f32;
    for _ in 0..180 {
        run(&mut stage, 1);
        let surface = stage
            .water()
            .sample(2.0, 0.0)
            .expect("the pool holds water")
            .surface;
        largest = largest.max(surface.abs());
    }
    assert!(
        largest > 0.03,
        "the surface two metres away moved {largest}"
    );
}

/// A floor that never breaks, with its top at height zero.
fn hard_floor(stage: &mut Stage) {
    filled_body(
        stage,
        Dims {
            x: 100,
            y: 4,
            z: 100,
        },
        BodyKind::Static,
        -1,
        Vec3::new(-5.0, -0.4, -5.0),
        MaterialType::Unbreakable,
    );
}

/// Drops a concrete column of 10 by 40 by 10 cells onto a floor that never
/// breaks from a height in metres and returns how many voxels failed by half
/// a second after it would have landed.
fn voxels_a_dropped_column_loses(height: f32) -> u32 {
    let mut stage = Stage::new();
    hard_floor(&mut stage);
    filled_body(
        &mut stage,
        Dims {
            x: 10,
            y: 40,
            z: 10,
        },
        BodyKind::Dynamic,
        -1,
        Vec3::new(0.0, height, 0.0),
        MaterialType::Concrete,
    );
    let steps = ((2.0 * height / 9.81).sqrt() * 60.0) as u32 + 30;
    let mut failed = 0;
    for _ in 0..steps {
        run(&mut stage, 1);
        failed += stage.destruction_stats().failed_voxels;
    }
    failed
}

/// The energy of a landing crushes what lands: a column that falls far loses
/// several times the voxels of one that falls a little, and neither is
/// destroyed whole.
#[test]
fn a_longer_fall_crushes_more_of_what_lands() {
    let short = voxels_a_dropped_column_loses(1.5);
    let long = voxels_a_dropped_column_loses(12.0);
    assert!(long >= 400, "a fall of twelve metres crushed {long}");
    assert!(long > 3 * short, "{long} against {short}");
    assert!(long < 2000, "most of the column is left: {long}");
}

/// A body that is set down and rests crushes nothing.
#[test]
fn resting_crushes_nothing() {
    let mut stage = Stage::new();
    hard_floor(&mut stage);
    filled_body(
        &mut stage,
        Dims {
            x: 20,
            y: 20,
            z: 20,
        },
        BodyKind::Dynamic,
        -1,
        Vec3::new(0.0, 0.05, 0.0),
        MaterialType::Plaster,
    );
    for _ in 0..300 {
        run(&mut stage, 1);
        assert_eq!(stage.destruction_stats().failed_voxels, 0);
    }
}

/// Both bodies of a collision are crushed, the weaker material the most:
/// concrete that lands on a wooden floor crushes into it and loses little.
#[test]
fn the_weaker_body_is_crushed_the_most() {
    let mut stage = Stage::new();
    let floor = filled_body(
        &mut stage,
        Dims { x: 40, y: 6, z: 40 },
        BodyKind::Static,
        0,
        Vec3::new(-2.0, 0.0, -2.0),
        MaterialType::Wood,
    );
    let block = filled_body(
        &mut stage,
        Dims {
            x: 14,
            y: 14,
            z: 14,
        },
        BodyKind::Dynamic,
        -1,
        Vec3::new(-0.7, 6.0, -0.7),
        MaterialType::Concrete,
    );
    let solid = |stage: &Stage, body: Handle| {
        stage
            .voxel_body(body)
            .and_then(|body| stage.voxel_grid(body.grid))
            .map_or(0, |grid| {
                grid.cells().iter().filter(|cell| **cell != 0).count()
            })
    };
    let (wood, concrete) = (solid(&stage, floor), solid(&stage, block));
    run(&mut stage, 90);
    let wood_lost = wood - solid(&stage, floor);
    let concrete_lost = concrete - solid(&stage, block);
    assert!(wood_lost >= 50, "the floor lost {wood_lost}");
    assert!(
        wood_lost > 4 * concrete_lost,
        "{wood_lost} of wood against {concrete_lost} of concrete"
    );
    assert!(
        concrete_lost < concrete / 2,
        "the block lost {concrete_lost}"
    );
}

/// A heavy block that lands on a thin floor has weight behind it: the floor
/// gives way under it, a hole about the size of the block and no wider, and
/// the block goes on through with the speed it has left instead of coming
/// to rest on what it broke.
#[test]
fn a_heavy_block_goes_through_a_thin_floor() {
    let mut stage = Stage::new();
    hard_floor(&mut stage);
    let dims = Dims { x: 50, y: 3, z: 50 };
    let floor = stage
        .create_voxel_body_at(
            VoxelBodyConfig {
                dims,
                kind: BodyKind::Static,
                anchor_below: -1,
                anchor_sides: true,
            },
            Transform::new(Basis::IDENTITY, Vec3::new(-2.5, 4.0, -2.5)),
        )
        .expect("the floor is created");
    let grid = stage.voxel_body(floor).expect("the floor is live").grid;
    stage
        .voxel_grid_mut(grid)
        .expect("the grid is live")
        .fill(
            CellBox {
                min: Coord { x: 0, y: 0, z: 0 },
                max: Coord {
                    x: dims.x - 1,
                    y: dims.y - 1,
                    z: dims.z - 1,
                },
            },
            material_band_first(MaterialType::Wood),
        )
        .expect("the cells are filled");
    let block = filled_body(
        &mut stage,
        Dims {
            x: 14,
            y: 14,
            z: 14,
        },
        BodyKind::Dynamic,
        -1,
        Vec3::new(-0.7, 9.0, -0.7),
        MaterialType::Concrete,
    );
    let whole = 50 * 3 * 50;
    let mut lowest = f32::MAX;
    let mut fastest_below = 0.0_f32;
    for _ in 0..110 {
        run(&mut stage, 1);
        let Some(rigid) = stage
            .voxel_body_rigid_body(block)
            .map(|rigid| RigidHandle::new(rigid.index, rigid.generation))
        else {
            break;
        };
        let body = stage.physics().rigid_body(rigid);
        lowest = lowest.min(body.position().y);
        if body.position().y < 4.0 {
            fastest_below = fastest_below.max(-body.linear_velocity().y);
        }
    }
    let left = stage
        .voxel_grid(grid)
        .expect("the floor is live")
        .cells()
        .iter()
        .filter(|cell| **cell != 0)
        .count();
    assert!(lowest < 3.0, "the block got down to {lowest}");
    assert!(fastest_below > 3.0, "it went on at {fastest_below}");
    assert!(left < whole - 150, "the floor kept {left}");
    assert!(left > whole / 2, "the floor kept {left}");
}

/// Where the nine legs of the table of [`table`] stand, in cells.
const LEGS: [u32; 3] = [0, 20, 40];

/// A table that stands on the ground: a concrete top of 4.8 m a side and
/// 0.8 m thick on nine plaster legs 0.8 m thick and 3.2 m tall, held where
/// the legs stand. Returns the body.
fn table(stage: &mut Stage) -> Handle {
    table_on(stage, MaterialType::Plaster)
}

/// The table of [`table`] with legs of a material.
fn table_on(stage: &mut Stage, legs: MaterialType) -> Handle {
    let dims = Dims {
        x: 48,
        y: 40,
        z: 48,
    };
    let body = stage
        .create_voxel_body_at(
            VoxelBodyConfig {
                dims,
                kind: BodyKind::Static,
                anchor_below: 0,
                anchor_sides: false,
            },
            Transform::new(Basis::IDENTITY, Vec3::ZERO),
        )
        .expect("the body is created");
    let handle = stage.voxel_body(body).expect("the body is live").grid;
    let grid = stage.voxel_grid_mut(handle).expect("the grid is live");
    let mut fill = |min: [u32; 3], max: [u32; 3], material: MaterialType| {
        grid.fill(
            CellBox {
                min: Coord {
                    x: min[0],
                    y: min[1],
                    z: min[2],
                },
                max: Coord {
                    x: max[0],
                    y: max[1],
                    z: max[2],
                },
            },
            material_band_first(material),
        )
        .expect("the cells are filled");
    };
    fill([0, 32, 0], [47, 39, 47], MaterialType::Concrete);
    for x in LEGS {
        for z in LEGS {
            fill([x, 0, z], [x + 7, 31, z + 7], legs);
        }
    }
    body
}

/// Carves the middle out of the legs of a table as that of [`table`], with
/// legs of foliage, that `gone` picks by where they stand, steps the stage
/// for three seconds and returns how many voxels failed after the holes were
/// carved and the most voxels a dynamic body held at any step.
fn table_without_legs(gone: impl Fn(u32, u32) -> bool) -> (u32, usize) {
    let mut stage = Stage::new();
    hard_floor(&mut stage);
    table_on(&mut stage, MaterialType::Foliage);
    run(&mut stage, 2);
    for x in LEGS {
        for z in LEGS {
            if gone(x, z) {
                let at = |cell: u32| (cell as f32 + 4.0) * 0.1;
                stage.make_hole(Vec3::new(at(x), 1.6, at(z)), 0.7, 0.7, 0.7);
            }
        }
    }
    run(&mut stage, 5);
    let mut failed = 0;
    let mut largest = 0;
    for _ in 0..180 {
        run(&mut stage, 1);
        failed += stage.destruction_stats().failed_voxels;
        let moving = stage
            .voxel_bodies()
            .iter()
            .filter(|body| stage.voxel_body_kind(**body) == Some(BodyKind::Dynamic))
            .filter_map(|body| stage.voxel_body_grid(*body))
            .filter_map(|handle| stage.voxel_grid(handle))
            .map(|grid| grid.cells().iter().filter(|cell| **cell != 0).count())
            .max()
            .unwrap_or(0);
        largest = largest.max(moving);
    }
    (failed, largest)
}

/// A structure carries its load: a table that keeps one of its nine weak
/// legs is more than the leg can bear, so the top comes away from it and
/// comes down, though it was joined to the ground all the while.
#[test]
fn a_table_comes_down_when_most_of_its_legs_are_gone() {
    let (failed, largest) = table_without_legs(|x, z| (x, z) != (20, 20));
    assert!(failed > 0, "the top broke off the leg that was left");
    assert!(
        largest >= 48 * 48 * 8 / 2,
        "the top came down as {largest} voxels"
    );
}

/// A structure that has lost a little stands: with two of its nine legs gone
/// the table breaks nowhere else and nothing comes loose.
#[test]
fn a_table_stands_when_few_of_its_legs_are_gone() {
    let (failed, largest) = table_without_legs(|x, z| (x, z) == (40, 40) || (x, z) == (0, 20));
    assert_eq!(failed, 0, "nothing else broke");
    assert!(
        largest < 8 * 8 * 32,
        "only what the holes cut loose fell: {largest} voxels"
    );
}

/// Sets a block of 4 m a side, of `layers` voxels of a material, down on the
/// table of [`table`], which is watched for a nick in one leg, and returns
/// how many voxels of the table are still held in place eight seconds
/// later.
fn table_left_under_a_block(layers: u32, material: MaterialType) -> usize {
    let mut stage = Stage::new();
    hard_floor(&mut stage);
    table(&mut stage);
    run(&mut stage, 2);
    stage.make_hole(Vec3::new(4.8, 1.6, 4.8), 0.3, 0.3, 0.3);
    run(&mut stage, 60);
    filled_body(
        &mut stage,
        Dims {
            x: 40,
            y: layers,
            z: 40,
        },
        BodyKind::Dynamic,
        -1,
        Vec3::new(0.4, 4.02, 0.4),
        material,
    );
    run(&mut stage, 480);
    stage
        .voxel_bodies()
        .iter()
        .filter(|body| stage.voxel_body_kind(**body) == Some(BodyKind::Static))
        .filter_map(|body| stage.voxel_body_grid(*body))
        .filter_map(|handle| stage.voxel_grid(handle))
        .filter(|grid| grid.dims().x < 100)
        .map(|grid| grid.cells().iter().filter(|cell| **cell != 0).count())
        .sum()
}

/// What rests on a structure loads it: a table bears a concrete slab of
/// thirty tonnes that is set down on it, and gives way under a block of
/// metal of sixteen hundred, though nothing struck it: the top and most of
/// the legs are no longer held.
#[test]
fn a_table_gives_way_under_what_is_set_on_it() {
    let whole = 48 * 48 * 8 + 9 * 8 * 8 * 32;
    let light = table_left_under_a_block(8, MaterialType::Concrete);
    assert!(light > whole * 9 / 10, "the table kept {light} of {whole}");
    let heavy = table_left_under_a_block(128, MaterialType::HeavyMetal);
    assert!(heavy < whole * 2 / 3, "the table kept {heavy} of {whole}");
}
