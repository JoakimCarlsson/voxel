//! A headless stress run of the stage's voxel physics.
//!
//! Runs fixed scenarios with no window or device, and prints the time each
//! spent per step, per phase of the physics world and per frame assembly,
//! with a checksum of the final poses that shows whether a change altered the
//! simulation. `VOXEL_STRESS_THREADS` sets the thread count of the physics
//! and `VOXEL_STRESS_TRACE` prints every step that took over four
//! milliseconds.
//!
//! ```sh
//! cargo run --release -p voxel_stage --example physics_stress -- [pile|wreck|rest|crater|blast] [scale]
//! ```

#![allow(
    clippy::expect_used,
    reason = "a benchmark stops by panicking when its scene cannot be built"
)]

use std::time::Instant;

use voxel_grid::{CellBox, Coord, Dims, MaterialType, material_band_first};
use voxel_math::{Basis, Transform, Vec3};
use voxel_physics::body::RigidHandle;
use voxel_physics::world::Timings;
use voxel_render::frame::Extent;
use voxel_scene::BodyKind;
use voxel_slot::Handle;
use voxel_stage::{Stage, VoxelBodyConfig};

/// The size of the target the frames are assembled for.
const EXTENT: Extent = Extent {
    width: 1600,
    height: 900,
};

/// A deterministic sequence of pseudo-random numbers.
struct Sequence(u64);

impl Sequence {
    /// Returns the next number, at least zero and below `limit`.
    fn below(&mut self, limit: u32) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        u32::try_from((self.0 >> 33) % u64::from(limit.max(1))).unwrap_or(0)
    }
}

/// The time a run spent, summed over its steps.
#[derive(Default)]
struct Totals {
    /// Steps run.
    steps: u32,
    /// Milliseconds in `Stage::step_physics`.
    step_ms: f64,
    /// The longest step in milliseconds.
    worst_step_ms: f64,
    /// Milliseconds assembling frames.
    frame_ms: f64,
    /// The phases of the physics world, summed.
    world: Timings,
    /// Bodies destruction created.
    created: u64,
    /// The phases of the physics world in the longest step.
    worst: Timings,
    /// Bodies destruction created in the longest step.
    worst_created: u32,
}

/// Creates a filled voxel body at a position.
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

/// Creates static rock ground of four tiles around the origin.
fn ground(stage: &mut Stage) {
    for (x, z) in [(-25.6, -25.6), (0.0, -25.6), (-25.6, 0.0), (0.0, 0.0)] {
        filled_body(
            stage,
            Dims {
                x: 256,
                y: 4,
                z: 256,
            },
            BodyKind::Static,
            0,
            Vec3::new(x, -0.4, z),
            MaterialType::Rock,
        );
    }
}

/// Creates a block of falling cubes of mixed sizes, `side` cubes along x and
/// z and `layers` high.
fn falling_cubes(stage: &mut Stage, side: u32, layers: u32) {
    let mut sequence = Sequence(7);
    for layer in 0..layers {
        for row in 0..side {
            for column in 0..side {
                let cells = 3 + sequence.below(6);
                let jitter = f32::from(u16::try_from(sequence.below(20)).unwrap_or(0)) * 0.01;
                let x = (f32::from(u16::try_from(column).unwrap_or(0))
                    - f32::from(u16::try_from(side).unwrap_or(0)) * 0.5)
                    * 1.0
                    + jitter;
                let z = (f32::from(u16::try_from(row).unwrap_or(0))
                    - f32::from(u16::try_from(side).unwrap_or(0)) * 0.5)
                    * 1.0
                    + jitter;
                let y = 1.0 + f32::from(u16::try_from(layer).unwrap_or(0)) * 1.1;
                filled_body(
                    stage,
                    Dims {
                        x: cells,
                        y: cells,
                        z: cells,
                    },
                    BodyKind::Dynamic,
                    -1,
                    Vec3::new(x, y, z),
                    MaterialType::Wood,
                );
            }
        }
    }
}

/// Creates brick walls and a heavy ball flying at each.
fn walls_and_balls(stage: &mut Stage, walls: u32) {
    for wall in 0..walls {
        let offset = (f32::from(u16::try_from(wall).unwrap_or(0))
            - f32::from(u16::try_from(walls).unwrap_or(0)) * 0.5)
            * 7.0;
        filled_body(
            stage,
            Dims { x: 60, y: 40, z: 5 },
            BodyKind::Static,
            1,
            Vec3::new(offset, 0.0, 2.0),
            MaterialType::Brick,
        );
        for shot in 0..3_u16 {
            let ball = filled_body(
                stage,
                Dims { x: 8, y: 8, z: 8 },
                BodyKind::Dynamic,
                -1,
                Vec3::new(
                    offset + 0.6 + f32::from(shot) * 1.8,
                    0.6 + f32::from(shot) * 0.9,
                    -3.0 - f32::from(shot) * 6.0,
                ),
                MaterialType::HeavyMetal,
            );
            let rigid = stage
                .voxel_body_rigid_body(ball)
                .expect("the ball is dynamic");
            stage
                .physics_mut()
                .rigid_body_mut(RigidHandle::new(rigid.index, rigid.generation))
                .set_linear_velocity(Vec3::new(0.0, 1.5, 24.0));
        }
    }
}

/// Steps the stage and assembles a frame after each step, adding the time to
/// the totals.
fn run(stage: &mut Stage, steps: u32, totals: &mut Totals) {
    for _ in 0..steps {
        let mark = Instant::now();
        stage.step_physics().expect("the step succeeds");
        let step_ms = mark.elapsed().as_secs_f64() * 1000.0;
        totals.steps += 1;
        totals.step_ms += step_ms;
        totals.created += u64::from(stage.destruction_stats().bodies_created);
        let timings = *stage.physics().timings();
        if std::env::var_os("VOXEL_STRESS_TRACE").is_some() && step_ms > 4.0 {
            println!(
                "    step {}: {step_ms:.2} ms, collide {:.2} continuous {:.2} created {}",
                totals.steps,
                timings.collide_ms,
                timings.continuous_ms,
                stage.destruction_stats().bodies_created
            );
        }
        if step_ms > totals.worst_step_ms {
            totals.worst_step_ms = step_ms;
            totals.worst = timings;
            totals.worst_created = stage.destruction_stats().bodies_created;
        }
        totals.world.step_ms += timings.step_ms;
        totals.world.broad_phase_ms += timings.broad_phase_ms;
        totals.world.pairs_ms += timings.pairs_ms;
        totals.world.state_ms += timings.state_ms;
        totals.world.collide_ms += timings.collide_ms;
        totals.world.prepare_ms += timings.prepare_ms;
        totals.world.solve_ms += timings.solve_ms;
        totals.world.store_ms += timings.store_ms;
        totals.world.continuous_ms += timings.continuous_ms;
        totals.world.finish_ms += timings.finish_ms;
        totals.world.sleep_ms += timings.sleep_ms;

        let mark = Instant::now();
        stage.resolve_transforms();
        stage.apply_transform_interpolation(0.5);
        let frame = stage.render_frame(EXTENT);
        std::hint::black_box(&frame);
        drop(frame);
        totals.frame_ms += mark.elapsed().as_secs_f64() * 1000.0;
    }
}

/// A checksum of the pose of every rigid body, in handle order.
fn checksum(stage: &Stage) -> u64 {
    let world = stage.physics();
    let mut handles: Vec<Handle> = stage.rigid_bodies().collect();
    handles.sort_by_key(|handle| (handle.index, handle.generation));
    let mut sum = 0xcbf2_9ce4_8422_2325_u64;
    for handle in handles {
        let body = world.rigid_body(RigidHandle::new(handle.index, handle.generation));
        let position = body.position();
        for value in [position.x, position.y, position.z] {
            sum = (sum ^ u64::from(value.to_bits())).wrapping_mul(0x0100_0000_01b3);
        }
    }
    sum
}

/// Prints the totals of a run under a label.
fn report(label: &str, stage: &Stage, totals: &Totals) {
    let steps = f64::from(totals.steps.max(1));
    let stats = stage.physics().stats();
    let world = &totals.world;
    println!(
        "{label}: steps {} | step {:.3} ms (worst {:.2}) | frame {:.3} ms | bodies awake {} asleep {} static {} | contacts {} of {} pairs, {} recycled | grids {} | created {} | checksum {:016x}",
        totals.steps,
        totals.step_ms / steps,
        totals.worst_step_ms,
        totals.frame_ms / steps,
        stats.awake_bodies,
        stats.sleeping_bodies,
        stats.static_bodies,
        stats.touching_contacts,
        stats.broad_phase_pairs,
        stats.recycled_contacts,
        stage.voxel_grids().len(),
        totals.created,
        checksum(stage),
    );
    println!(
        "    world {:.3} = broad {:.3} pairs {:.3} state {:.3} collide {:.3} prepare {:.3} solve {:.3} store {:.3} continuous {:.3} finish {:.3} sleep {:.3} | scene {:.3}",
        world.step_ms / steps,
        world.broad_phase_ms / steps,
        world.pairs_ms / steps,
        world.state_ms / steps,
        world.collide_ms / steps,
        world.prepare_ms / steps,
        world.solve_ms / steps,
        world.store_ms / steps,
        world.continuous_ms / steps,
        world.finish_ms / steps,
        world.sleep_ms / steps,
        (totals.step_ms - world.step_ms) / steps,
    );
    let worst = &totals.worst;
    println!(
        "    worst step: world {:.2} = broad {:.2} pairs {:.2} collide {:.2} prepare {:.2} solve {:.2} continuous {:.2} finish {:.2} | scene {:.2} | created {}",
        worst.step_ms,
        worst.broad_phase_ms,
        worst.pairs_ms,
        worst.collide_ms,
        worst.prepare_ms,
        worst.solve_ms,
        worst.continuous_ms,
        worst.finish_ms,
        totals.worst_step_ms - worst.step_ms,
        totals.worst_created,
    );
}
/// Creates an empty stage whose physics runs on the number of threads named
/// by the `VOXEL_STRESS_THREADS` variable, or the default without it.
fn new_stage() -> Stage {
    let mut stage = Stage::new();
    if let Some(threads) = std::env::var("VOXEL_STRESS_THREADS")
        .ok()
        .and_then(|text| text.parse::<u32>().ok())
    {
        let mut settings = *stage.physics().settings();
        settings.worker_threads = threads;
        stage.physics_mut().set_settings(&settings);
    }
    stage
}

/// Drops a block of cubes on the ground with destruction off, then measures
/// the pile again once it has come to rest.
fn pile(scale: u32) {
    let mut stage = new_stage();
    stage.destruction_settings_mut().enabled = false;
    ground(&mut stage);
    falling_cubes(&mut stage, 12 * scale, 10);
    let mut totals = Totals::default();
    run(&mut stage, 400, &mut totals);
    report("pile", &stage, &totals);
}

/// Lets a pile come to rest and measures the steps and frames of a world in
/// which nearly everything sleeps.
fn rest(scale: u32) {
    let mut stage = new_stage();
    stage.destruction_settings_mut().enabled = false;
    ground(&mut stage);
    falling_cubes(&mut stage, 12 * scale, 3);
    let mut settle = Totals::default();
    let mut steps = 0;
    while steps < 3000 && (steps < 60 || stage.physics().stats().awake_bodies > 0) {
        run(&mut stage, 20, &mut settle);
        steps += 20;
    }
    let mut totals = Totals::default();
    run(&mut stage, 300, &mut totals);
    report("rest", &stage, &totals);
}

/// Shoots heavy balls through brick walls with destruction on.
fn wreck(scale: u32) {
    let mut stage = new_stage();
    ground(&mut stage);
    walls_and_balls(&mut stage, 6 * scale);
    let mut totals = Totals::default();
    run(&mut stage, 360, &mut totals);
    report("wreck", &stage, &totals);
}

/// Drops heavy balls on a thick slab of terrain, a few every few steps, so
/// that most steps fracture a large grid.
fn crater(scale: u32) {
    let mut stage = new_stage();
    filled_body(
        &mut stage,
        Dims {
            x: 256,
            y: 16 * scale.min(16),
            z: 256,
        },
        BodyKind::Static,
        0,
        Vec3::new(
            -12.8,
            -1.6 * f32::from(u16::try_from(scale.min(16)).unwrap_or(1)),
            -12.8,
        ),
        MaterialType::Brick,
    );
    let mut sequence = Sequence(11);
    let mut totals = Totals::default();
    for _ in 0..60 {
        for _ in 0..3 {
            let x = f32::from(u16::try_from(sequence.below(200)).unwrap_or(0)) * 0.1 - 10.0;
            let z = f32::from(u16::try_from(sequence.below(200)).unwrap_or(0)) * 0.1 - 10.0;
            let ball = filled_body(
                &mut stage,
                Dims { x: 6, y: 6, z: 6 },
                BodyKind::Dynamic,
                -1,
                Vec3::new(x, 3.0, z),
                MaterialType::HeavyMetal,
            );
            let rigid = stage
                .voxel_body_rigid_body(ball)
                .expect("the ball is dynamic");
            stage
                .physics_mut()
                .rigid_body_mut(RigidHandle::new(rigid.index, rigid.generation))
                .set_linear_velocity(Vec3::new(0.0, -26.0, 0.0));
        }
        run(&mut stage, 6, &mut totals);
    }
    report("crater", &stage, &totals);
}

/// Creates a hollow building of brick walls and concrete floors with plaster
/// partitions, `storeys` high, standing at `at`.
fn building(stage: &mut Stage, storeys: u32, at: Vec3) {
    let dims = Dims {
        x: 200,
        y: 30 * storeys + 2,
        z: 120,
    };
    let body = stage
        .create_voxel_body_at(
            VoxelBodyConfig {
                dims,
                kind: BodyKind::Static,
                anchor_below: 1,
                anchor_sides: false,
            },
            Transform::new(Basis::IDENTITY, at),
        )
        .expect("the building is created");
    let grid = stage.voxel_body(body).expect("the building is live").grid;
    let grid = stage.voxel_grid_mut(grid).expect("the grid is live");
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
    let (far_x, top, far_z) = (dims.x - 1, dims.y - 1, dims.z - 1);
    for storey in 0..=storeys {
        let floor = storey * 30;
        fill(
            [0, floor, 0],
            [far_x, floor + 1, far_z],
            MaterialType::Concrete,
        );
    }
    fill([0, 0, 0], [far_x, top, 3], MaterialType::Brick);
    fill([0, 0, far_z - 3], [far_x, top, far_z], MaterialType::Brick);
    fill([0, 0, 0], [3, top, far_z], MaterialType::Brick);
    fill([far_x - 3, 0, 0], [far_x, top, far_z], MaterialType::Brick);
    for wall in 1..5_u32 {
        let x = wall * 40;
        fill([x, 0, 0], [x + 1, top, far_z], MaterialType::Plaster);
    }
    fill([0, 0, 60], [far_x, top, 61], MaterialType::Plaster);
}

/// Carves explosion holes into buildings, a few every few steps, and blows
/// the loose bodies near each away, so that most steps carve a large grid and
/// simulate its rubble.
fn blast(scale: u32) {
    let mut stage = new_stage();
    ground(&mut stage);
    for index in 0..scale {
        let along = f32::from(u16::try_from(index).unwrap_or(0));
        building(&mut stage, 4, Vec3::new(-10.0, 0.0, -6.0 + along * 14.0));
    }
    let mut sequence = Sequence(23);
    let mut totals = Totals::default();
    for _ in 0..40 {
        for index in 0..scale {
            let along = f32::from(u16::try_from(index).unwrap_or(0));
            let x = f32::from(u16::try_from(sequence.below(180)).unwrap_or(0)) * 0.1 - 9.0;
            let y = f32::from(u16::try_from(sequence.below(110)).unwrap_or(0)) * 0.1 + 0.5;
            let z = f32::from(u16::try_from(sequence.below(110)).unwrap_or(0)) * 0.1 - 5.5;
            let point = Vec3::new(x, y, z + along * 14.0);
            stage.make_hole(point, 3.6, 3.06, 2.16);
            let pushed: Vec<(RigidHandle, Vec3)> = stage
                .rigid_bodies()
                .map(|handle| RigidHandle::new(handle.index, handle.generation))
                .filter_map(|handle| {
                    let body = stage.physics().find_rigid_body(handle)?;
                    let away = body.position() - point;
                    let distance = away.length();
                    (distance < 8.0 && distance > 0.05).then(|| {
                        let push = away * (12.0 * (1.0 - distance / 8.0) / distance);
                        (handle, body.linear_velocity() + push)
                    })
                })
                .collect();
            for (handle, velocity) in pushed {
                stage
                    .physics_mut()
                    .rigid_body_mut(handle)
                    .set_linear_velocity(velocity);
            }
        }
        run(&mut stage, 9, &mut totals);
    }
    report("blast", &stage, &totals);
    let mut sizes = [0_u32; 6];
    for &body in stage.voxel_bodies() {
        if stage.voxel_body_kind(body) != Some(BodyKind::Dynamic) {
            continue;
        }
        let Some(grid) = stage
            .voxel_body_grid(body)
            .and_then(|grid| stage.voxel_grid(grid))
        else {
            continue;
        };
        let cells = grid.cells().iter().filter(|cell| **cell != 0).count();
        let slot = match cells {
            0..=1 => 0,
            2..=4 => 1,
            5..=16 => 2,
            17..=50 => 3,
            51..=500 => 4,
            _ => 5,
        };
        sizes[slot] += 1;
    }
    println!("    pieces of 1, 2-4, 5-16, 17-50, 51-500, more cells: {sizes:?}");
}

/// Runs the scenario named by the first argument, or all of them, at the
/// scale given by the second.
fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let name = arguments.first().map_or("all", String::as_str);
    let scale = arguments
        .get(1)
        .and_then(|text| text.parse::<u32>().ok())
        .unwrap_or(1)
        .max(1);
    if matches!(name, "pile" | "all") {
        pile(scale);
    }
    if matches!(name, "wreck" | "all") {
        wreck(scale);
    }
    if matches!(name, "rest" | "all") {
        rest(scale);
    }
    if matches!(name, "crater" | "all") {
        crater(scale);
    }
    if matches!(name, "blast" | "all") {
        blast(scale);
    }
}
