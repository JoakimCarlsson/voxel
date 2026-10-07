//! Voxel bodies in the stage's physics: their shapes, debris and the removal
//! of bodies that fall out of the world.

use voxel_grid::{CellBox, Coord, Dims, MaterialType, material_band_first};
use voxel_math::{Basis, Transform, Vec3};
use voxel_physics::body::RigidHandle;
use voxel_scene::BodyKind;
use voxel_slot::Handle;
use voxel_stage::{LOWEST_BODY_HEIGHT, Stage, VoxelBodyConfig};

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
