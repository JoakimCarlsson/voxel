//! Voxel bodies made from a blueprint against bodies filled through their
//! grid: the same voxels, the same shapes and the same simulation.

use voxel_grid::{Coord, Dims, Material, MaterialType, material_band_first};
use voxel_math::{Basis, Transform, Vec3};
use voxel_physics::body::{RigidHandle, StaticHandle};
use voxel_render::frame::{Extent, GridDims, grid_occupancy};
use voxel_scene::BodyKind;
use voxel_slot::Handle;
use voxel_stage::{Stage, VoxelBodyBlueprint, VoxelBodyConfig, default_palette};

/// The extent of the ground of the tests.
const GROUND: Dims = Dims {
    x: 32,
    y: 20,
    z: 32,
};

/// The extent of the body dropped on the ground.
const CRATE: Dims = Dims { x: 4, y: 5, z: 3 };

/// How a body of the tests is made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    /// Created empty, then given its palette and its voxels.
    Filled,
    /// From a blueprint.
    Blueprint,
    /// From a blueprint whose mass was summed ahead.
    BlueprintWithMass,
    /// From a blueprint built on another thread.
    BlueprintFromThread,
}

/// The palette of the tests: the default one with two entries changed, so a
/// body that kept the default palette would differ.
fn palette() -> Vec<Material> {
    let mut palette = default_palette();
    let rock = usize::from(material_band_first(MaterialType::Rock));
    palette[rock].friction = 0.85;
    let wood = usize::from(material_band_first(MaterialType::Wood));
    palette[wood].density = 450.0;
    palette[wood].restitution = 0.2;
    palette
}

/// Ground that is solid up to a wavy surface, of rock under a layer of dirt.
fn ground_cells() -> Vec<u8> {
    let dims = GROUND;
    let mut cells = vec![0u8; dims.volume()];
    for z in 0..dims.z {
        for x in 0..dims.x {
            let wave = (x as f32 * 0.4).sin() + (z as f32 * 0.3).cos();
            let top = (12.0 + wave * 2.0) as u32;
            for y in 0..top {
                let kind = if y + 2 >= top {
                    MaterialType::Dirt
                } else {
                    MaterialType::Rock
                };
                cells[(x + dims.x * (y + dims.y * z)) as usize] = material_band_first(kind);
            }
        }
    }
    cells
}

/// A wooden crate with one corner cut off, so its centre of mass is not the
/// middle of its grid.
fn crate_cells() -> Vec<u8> {
    let dims = CRATE;
    let mut cells = vec![material_band_first(MaterialType::Wood); dims.volume()];
    cells[0] = 0;
    cells[1] = 0;
    cells
}

/// The configuration of a body of an extent and a kind, anchored at its
/// lowest layer when it does not move.
fn config(dims: Dims, kind: BodyKind) -> VoxelBodyConfig {
    VoxelBodyConfig {
        dims,
        kind,
        anchor_below: if kind == BodyKind::Dynamic { -1 } else { 0 },
        anchor_sides: kind != BodyKind::Dynamic,
    }
}

/// Makes a body at a position in one of the ways and returns its handle.
fn make(
    stage: &mut Stage,
    way: Way,
    dims: Dims,
    kind: BodyKind,
    at: Vec3,
    cells: Vec<u8>,
) -> Handle {
    let pose = Transform::new(Basis::IDENTITY, at);
    let palette = palette();
    match way {
        Way::Filled => {
            let body = stage
                .create_voxel_body_at(config(dims, kind), pose)
                .expect("the body is created");
            let grid = stage.voxel_body_grid(body).expect("the body has a grid");
            let target = stage.voxel_grid_mut(grid).expect("the grid is live");
            target.set_palette(&palette).expect("the palette fits");
            target.set_cells(&cells).expect("the cells fit");
            body
        }
        Way::Blueprint | Way::BlueprintWithMass | Way::BlueprintFromThread => {
            let build = move || VoxelBodyBlueprint::build(dims, &palette, cells);
            let blueprint = if way == Way::BlueprintFromThread {
                std::thread::spawn(build).join().expect("the thread ends")
            } else {
                build()
            }
            .expect("the blueprint is built");
            let blueprint = if way == Way::BlueprintWithMass {
                blueprint.with_mass()
            } else {
                blueprint
            };
            stage
                .create_voxel_body_from_blueprint_at(config(dims, kind), blueprint, pose)
                .expect("the body is created")
        }
    }
}

/// A stage with the ground made one way and the crate above it made another.
fn drop_scene(ground: Way, dropped: Way) -> (Stage, Handle, Handle) {
    let mut stage = Stage::new();
    let ground = make(
        &mut stage,
        ground,
        GROUND,
        BodyKind::Static,
        Vec3::new(-1.6, 0.0, -1.6),
        ground_cells(),
    );
    let dropped = make(
        &mut stage,
        dropped,
        CRATE,
        BodyKind::Dynamic,
        Vec3::new(0.13, 2.4, -0.21),
        crate_cells(),
    );
    (stage, ground, dropped)
}

/// The pose and velocities of every rigid body of a stage, in the world's
/// order.
fn rigid_states(stage: &Stage) -> Vec<(Transform, Vec3, Vec3)> {
    stage
        .rigid_bodies()
        .map(|handle| {
            let body = stage.rigid_body(handle).expect("the body is live");
            (
                *body.transform(),
                body.linear_velocity(),
                body.angular_velocity(),
            )
        })
        .collect()
}

/// Steps two stages together and fails at the first step after which their
/// rigid bodies differ in any bit of a pose or a velocity.
fn step_together(first: &mut Stage, second: &mut Stage, steps: u32) {
    for step in 0..steps {
        first.step_physics().expect("the step succeeds");
        second.step_physics().expect("the step succeeds");
        assert_eq!(
            rigid_states(first),
            rigid_states(second),
            "the stages differ after step {step}"
        );
    }
}

/// The physics handle of the rigid body of a voxel body.
fn rigid_of(stage: &Stage, body: Handle) -> RigidHandle {
    let rigid = stage
        .voxel_body_rigid_body(body)
        .expect("the body is dynamic");
    RigidHandle::new(rigid.index, rigid.generation)
}

/// The physics handle of the static body of a voxel body.
fn static_of(stage: &Stage, body: Handle) -> StaticHandle {
    let fixed = stage
        .voxel_body_static_body(body)
        .expect("the body is static");
    StaticHandle::new(fixed.index, fixed.generation)
}

/// A blueprint is handed between threads.
#[test]
fn a_blueprint_is_send_and_sync() {
    /// Compiles only for a type that crosses and is shared between threads.
    fn check<T: Send + Sync>() {}
    check::<VoxelBodyBlueprint>();
}

/// A body made from a blueprint has the voxels, the palette, the pose and the
/// collision shape of one filled through its grid, and its shape is there
/// before any step.
#[test]
fn a_blueprint_body_holds_what_a_filled_body_holds() {
    let (mut filled, filled_ground, _) = drop_scene(Way::Filled, Way::Filled);
    let (mut made, made_ground, _) = drop_scene(Way::Blueprint, Way::Blueprint);
    assert_eq!(
        made.physics()
            .static_body(static_of(&made, made_ground))
            .shape_count(),
        1
    );
    assert_eq!(made.entities().len(), filled.entities().len());
    filled.step_physics().expect("the step succeeds");
    made.step_physics().expect("the step succeeds");
    for (filled_body, made_body) in filled
        .voxel_bodies()
        .to_vec()
        .into_iter()
        .zip(made.voxel_bodies().to_vec())
    {
        let filled_state = *filled.voxel_body(filled_body).expect("the body is live");
        let made_state = *made.voxel_body(made_body).expect("the body is live");
        assert_eq!(filled_state.kind, made_state.kind);
        assert_eq!(filled_state.anchor_below, made_state.anchor_below);
        assert_eq!(filled_state.anchor_sides, made_state.anchor_sides);
        let filled_grid = filled.voxel_grid(filled_state.grid).expect("the grid");
        let made_grid = made.voxel_grid(made_state.grid).expect("the grid");
        assert_eq!(filled_grid.dims(), made_grid.dims());
        assert_eq!(filled_grid.cells(), made_grid.cells());
        assert_eq!(filled_grid.palette(), made_grid.palette());
        assert_eq!(filled_grid.transform(), made_grid.transform());
        assert_eq!(made_state.collider_version, made_grid.version());
        assert_eq!(filled_state.collider_version, filled_grid.version());
    }
    let filled_shapes = filled
        .physics()
        .static_body(static_of(&filled, filled_ground))
        .boxes();
    let made_shapes = made
        .physics()
        .static_body(static_of(&made, made_ground))
        .boxes();
    assert_eq!(filled_shapes, made_shapes);
}

/// A grid made from a blueprint counts its writes as any grid does: every
/// write advances the version, the colliders follow it, and the frame stops
/// handing the renderer the occupancy that was built for the old voxels.
#[test]
fn a_blueprint_grid_is_versioned_like_any_grid() {
    let (mut stage, ground, _) = drop_scene(Way::Blueprint, Way::Filled);
    let grid = stage.voxel_body_grid(ground).expect("the body has a grid");
    let extent = Extent {
        width: 64,
        height: 64,
    };
    let dims = GridDims {
        x: GROUND.x,
        y: GROUND.y,
        z: GROUND.z,
    };
    {
        let frame = stage.render_frame(extent);
        let drawn = frame
            .grids
            .iter()
            .find(|drawn| drawn.handle.index == grid.index)
            .expect("the ground is drawn");
        assert_eq!(drawn.materials, ground_cells().as_slice());
        assert_eq!(
            drawn.occupancy,
            Some(grid_occupancy(dims, &ground_cells()).as_slice())
        );
        let handed = frame
            .grids
            .iter()
            .filter(|drawn| drawn.occupancy.is_some())
            .count();
        assert_eq!(handed, 1);
    }
    stage.step_physics().expect("the step succeeds");
    let before = stage.voxel_grid(grid).expect("the grid is live").version();
    assert_eq!(
        stage
            .voxel_body(ground)
            .expect("the body is live")
            .collider_version,
        before
    );
    stage
        .voxel_grid_mut(grid)
        .expect("the grid is live")
        .set(Coord { x: 3, y: 2, z: 5 }, 0)
        .expect("the cell is inside");
    let after = stage.voxel_grid(grid).expect("the grid is live").version();
    assert_eq!(after, before + 1);
    {
        let frame = stage.render_frame(extent);
        assert!(frame.grids.iter().all(|drawn| drawn.occupancy.is_none()));
    }
    stage.step_physics().expect("the step succeeds");
    assert_eq!(
        stage
            .voxel_body(ground)
            .expect("the body is live")
            .collider_version,
        after
    );
}

/// A crate dropped on ground made from a blueprint moves, bit for bit, as one
/// dropped on ground filled through its grid, whichever way the crate itself
/// was made and whichever thread built the blueprints, and lands on it.
#[test]
fn a_body_dropped_on_a_blueprint_body_moves_as_on_a_filled_one() {
    for (ground, dropped) in [
        (Way::Blueprint, Way::Filled),
        (Way::Filled, Way::Blueprint),
        (Way::Blueprint, Way::BlueprintWithMass),
        (Way::BlueprintFromThread, Way::BlueprintFromThread),
    ] {
        let (mut filled, _, filled_crate) = drop_scene(Way::Filled, Way::Filled);
        let (mut made, _, made_crate) = drop_scene(ground, dropped);
        step_together(&mut filled, &mut made, 300);
        let start = 2.4;
        let rested = made
            .physics()
            .rigid_body(rigid_of(&made, made_crate))
            .position();
        assert!(rested.y < start - 0.5, "the crate fell: {rested:?}");
        assert!(rested.y > 0.9, "the crate rests on the ground: {rested:?}");
        assert_eq!(
            filled
                .physics()
                .rigid_body(rigid_of(&filled, filled_crate))
                .mass(),
            made.physics()
                .rigid_body(rigid_of(&made, made_crate))
                .mass()
        );
        assert_eq!(filled.voxel_bodies().len(), made.voxel_bodies().len());
    }
}

/// Digging the ground under a resting crate drops it the same way on ground
/// made from a blueprint as on ground filled through its grid.
#[test]
fn digging_a_blueprint_body_rebuilds_its_colliders() {
    let (mut filled, filled_ground, _) = drop_scene(Way::Filled, Way::Filled);
    let (mut made, made_ground, made_crate) = drop_scene(Way::Blueprint, Way::Blueprint);
    step_together(&mut filled, &mut made, 200);
    let rested = made
        .physics()
        .rigid_body(rigid_of(&made, made_crate))
        .position();
    for (stage, ground) in [(&mut filled, filled_ground), (&mut made, made_ground)] {
        let grid = stage.voxel_body_grid(ground).expect("the body has a grid");
        let target = stage.voxel_grid_mut(grid).expect("the grid is live");
        let dims = target.dims();
        target.retain_cells(|index| {
            let (x, y, z) = (
                index as u32 % dims.x,
                index as u32 / dims.x % dims.y,
                index as u32 / dims.x / dims.y,
            );
            y < 4 || !(8..26).contains(&x) || !(8..26).contains(&z)
        });
        let crate_body = stage.voxel_bodies()[1];
        let rigid = stage
            .voxel_body_rigid_body(crate_body)
            .expect("the crate is dynamic");
        stage
            .rigid_body_mut(rigid)
            .expect("the crate is live")
            .set_linear_velocity(Vec3::new(0.0, -0.5, 0.0));
    }
    step_together(&mut filled, &mut made, 200);
    let fallen = made
        .physics()
        .rigid_body(rigid_of(&made, made_crate))
        .position();
    assert!(
        fallen.y < rested.y - 0.25,
        "the crate fell into the hole: {rested:?} then {fallen:?}"
    );
}

/// A blueprint is refused for voxels that do not fill its extent, and a body
/// is refused, with no entity made, when it is configured with another extent.
#[test]
fn a_blueprint_of_the_wrong_size_is_refused() {
    let palette = palette();
    assert!(VoxelBodyBlueprint::build(CRATE, &palette, vec![0; 7]).is_err());
    assert!(VoxelBodyBlueprint::build(CRATE, &palette[..8], crate_cells()).is_err());
    let oversized = Dims { x: 300, y: 1, z: 1 };
    assert!(VoxelBodyBlueprint::build(oversized, &palette, vec![0; 300]).is_err());
    let blueprint =
        VoxelBodyBlueprint::build(CRATE, &palette, crate_cells()).expect("the blueprint is built");
    assert_eq!(blueprint.dims(), CRATE);
    assert_eq!(blueprint.cells(), crate_cells().as_slice());
    assert_eq!(blueprint.palette(), palette.as_slice());
    let mut stage = Stage::new();
    let entities = stage.entities().len();
    let refused = stage.create_voxel_body_from_blueprint_at(
        config(GROUND, BodyKind::Static),
        blueprint.clone(),
        Transform::IDENTITY,
    );
    assert!(refused.is_err());
    assert_eq!(stage.entities().len(), entities);
    assert!(stage.voxel_bodies().is_empty());
    let body = stage
        .create_voxel_body_from_blueprint_at(
            config(CRATE, BodyKind::Static),
            blueprint.clone(),
            Transform::IDENTITY,
        )
        .expect("the body is created");
    let entity = stage.voxel_body_entity(body);
    assert!(
        stage
            .create_voxel_body_from_blueprint(entity, config(CRATE, BodyKind::Static), blueprint)
            .is_err()
    );
}

/// A blueprint with no solid voxel makes a body with no shape, as filling a
/// grid with empty voxels does.
#[test]
fn an_empty_blueprint_makes_a_body_without_a_shape() {
    let mut stage = Stage::new();
    let body = make(
        &mut stage,
        Way::Blueprint,
        CRATE,
        BodyKind::Static,
        Vec3::ZERO,
        vec![0; CRATE.volume()],
    );
    stage.step_physics().expect("the step succeeds");
    assert_eq!(
        stage
            .physics()
            .static_body(static_of(&stage, body))
            .shape_count(),
        0
    );
}
