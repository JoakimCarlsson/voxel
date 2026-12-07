//! Physics benchmark: steps scenes of voxel bodies like a demolished
//! building's and prints step timings, phase medians and how often bodies
//! tunnel through each other or through static geometry.
//!
//! `cargo run --release -p voxel_physics --example bench -- [--threads N]
//! [--repeats R] [--scene NAME]`

use std::sync::Arc;
use std::time::Instant;

use voxel_math::{Basis, Quat, Transform, Vec3};
use voxel_physics::World;
use voxel_physics::body::RigidHandle;
use voxel_physics::material::Material;
use voxel_physics::settings::Settings;
use voxel_physics::shape::Cuboid;
use voxel_physics::voxels::{PALETTE_SIZE, SOLID, VoxelCollision};

/// The palette id cells are filled with.
const SOLID_ID: u8 = 60;

/// The edge of a cell in metres, as in the games.
const CELL: f32 = 0.1;

/// The command line options.
struct Options {
    /// Worker threads, 0 for automatic.
    threads: u32,
    /// How many times each scene is run; the medians of all runs are kept.
    repeats: u32,
    /// Only this scene, or all when empty.
    scene: String,
}

/// Parses the command line.
fn options() -> Options {
    let mut result = Options {
        threads: 0,
        repeats: 1,
        scene: String::new(),
    };
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let mut index = 0;
    while index + 1 < arguments.len() {
        let value = &arguments[index + 1];
        match arguments[index].as_str() {
            "--threads" => result.threads = value.parse().unwrap_or(0),
            "--repeats" => result.repeats = value.parse().unwrap_or(1).max(1),
            "--scene" => result.scene.clone_from(value),
            _ => {}
        }
        index += 2;
    }
    result
}

/// A pseudo random number generator that gives the same sequence everywhere.
struct Lcg(u32);

impl Lcg {
    /// The next number in `[0, 1)`.
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.0 >> 8) as f32 / 16_777_216.0
    }

    /// A number in `[low, high)`.
    fn range(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * self.next()
    }

    /// A whole number in `[low, high]`.
    fn int(&mut self, low: u32, high: u32) -> u32 {
        low + ((high - low + 1) as f32 * self.next()) as u32 % (high - low + 1)
    }
}

/// Which palette ids are solid: everything from 9 up, as in the engine.
fn physical() -> [bool; PALETTE_SIZE] {
    let mut table = [false; PALETTE_SIZE];
    for solid in table.iter_mut().skip(9) {
        *solid = true;
    }
    table
}

/// Builds a voxel shape whose box starts at the body origin from palette ids.
fn shape(dims: [u32; 3], ids: Vec<u8>) -> Cuboid {
    let voxels = VoxelCollision::new(
        dims,
        CELL,
        ids,
        &physical(),
        &vec![Material::default(); PALETTE_SIZE],
    );
    let center = voxels.half_extents();
    Cuboid::from_voxels(Arc::new(voxels), Transform::new(Basis::IDENTITY, center))
}

/// A solid block of cells.
fn block(dims: [u32; 3]) -> Cuboid {
    shape(dims, vec![SOLID_ID; (dims[0] * dims[1] * dims[2]) as usize])
}

/// A ragged chunk: a block with about a third of its cells knocked out,
/// always keeping the cells of its middle layer so that it holds together.
fn chunk(random: &mut Lcg, dims: [u32; 3]) -> Cuboid {
    let mut ids = vec![SOLID_ID; (dims[0] * dims[1] * dims[2]) as usize];
    for z in 0..dims[2] {
        for y in 0..dims[1] {
            for x in 0..dims[0] {
                if y != dims[1] / 2 && random.next() < 0.35 {
                    ids[(x + dims[0] * (y + dims[1] * z)) as usize] = 0;
                }
            }
        }
    }
    shape(dims, ids)
}

/// Adds a rigid body with one shape.
fn add(world: &mut World, shape: &Cuboid, position: Vec3, rotation: Quat) -> RigidHandle {
    let handle = world.create_rigid_body();
    let body = world.rigid_body_mut(handle);
    body.add_box(shape);
    body.set_position(position);
    body.set_rotation(rotation);
    handle
}

/// Adds a rigid body with one shape unless it would sink into a body already
/// there, so that a scene starts with no interpenetration.
fn add_free(
    world: &mut World,
    shape: &Cuboid,
    position: Vec3,
    rotation: Quat,
) -> Option<RigidHandle> {
    let handle = add(world, shape, position, rotation);
    let (center, radius) = bounds(world, handle);
    let blocked = world.ordered_rigid_bodies().into_iter().any(|other| {
        if other == handle {
            return false;
        }
        let (other_center, other_radius) = bounds(world, other);
        (center - other_center).length() <= radius + other_radius && overlaps(world, handle, other)
    });
    if blocked {
        world.destroy_rigid_body(handle).ok()?;
        return None;
    }
    Some(handle)
}

/// The centre and radius of a sphere around the first shape of a body.
fn bounds(world: &World, handle: RigidHandle) -> (Vec3, f32) {
    let body = world.rigid_body(handle);
    let shape = &body.boxes()[0];
    (
        body.transform().transform_point(shape.transform.origin),
        shape.half_extents.length(),
    )
}

/// Adds a static body of one voxel block at a position.
fn add_static(world: &mut World, dims: [u32; 3], position: Vec3) {
    let handle = world.create_static_body();
    let body = world.static_body_mut(handle);
    body.set_transform(&Transform::new(Basis::IDENTITY, position));
    body.add_box(&block(dims));
}

/// A world with the benchmark's settings and a voxel floor whose top is at
/// height zero, 120 m across.
fn world(threads: u32) -> World {
    let mut world = World::new();
    world.set_settings(&Settings {
        worker_threads: threads,
        ..Settings::default()
    });
    add_static(&mut world, [1200, 3, 1200], Vec3::new(-60.0, -0.3, -60.0));
    world
}

/// A random rotation.
fn rotation(random: &mut Lcg) -> Quat {
    let axis = Vec3::new(
        random.range(-1.0, 1.0),
        random.range(-1.0, 1.0),
        random.range(-1.0, 1.0) + 0.01,
    );
    Quat::from_axis_angle(axis.normalize(), random.range(0.0, std::f32::consts::TAU))
}

/// Builds a scene for a worker thread count.
type Builder = fn(u32) -> Scene;

/// A scene ready to step, with what is checked afterwards.
struct Scene {
    /// The world.
    world: World,
    /// How many steps to run.
    steps: u32,
    /// Pairs of bodies that must end on the sides they were thrown from, with
    /// the axis they were thrown along.
    crossings: Vec<(RigidHandle, RigidHandle, Vec3)>,
    /// Bodies thrown at a static wall at x = 0 from below zero, which must
    /// stay below it.
    walled: Vec<RigidHandle>,
}

/// 500 ragged chunks dropped into one heap.
fn pile(threads: u32) -> Scene {
    let mut world = world(threads);
    let mut random = Lcg(7);
    for index in 0..500 {
        let dims = [random.int(3, 9), random.int(3, 9), random.int(3, 9)];
        let position = Vec3::new(
            random.range(-3.0, 3.0),
            1.0 + index as f32 * 0.04,
            random.range(-3.0, 3.0),
        );
        let rotation = rotation(&mut random);
        add_free(&mut world, &chunk(&mut random, dims), position, rotation);
    }
    Scene {
        world,
        steps: 600,
        crossings: Vec::new(),
        walled: Vec::new(),
    }
}

/// A demolished block: 1200 debris crumbs and 200 large chunks standing in a
/// building's footprint, blown outward by an explosion at up to 34 m/s.
fn debris_burst(threads: u32) -> Scene {
    let mut world = world(threads);
    let mut random = Lcg(11);
    let mut bodies = Vec::new();
    for _ in 0..1200 {
        let dims = [random.int(1, 4), random.int(1, 3), random.int(1, 4)];
        let position = Vec3::new(
            random.range(-5.0, 5.0),
            random.range(0.2, 9.0),
            random.range(-5.0, 5.0),
        );
        let rotation = rotation(&mut random);
        if let Some(handle) = add_free(&mut world, &block(dims), position, rotation) {
            world.rigid_body_mut(handle).set_debris(true);
            bodies.push(handle);
        }
    }
    for _ in 0..200 {
        let dims = [random.int(8, 24), random.int(4, 16), random.int(2, 4)];
        let position = Vec3::new(
            random.range(-6.0, 6.0),
            random.range(0.5, 10.0),
            random.range(-6.0, 6.0),
        );
        let rotation = rotation(&mut random);
        bodies.extend(add_free(
            &mut world,
            &chunk(&mut random, dims),
            position,
            rotation,
        ));
    }
    for handle in bodies {
        let body = world.rigid_body_mut(handle);
        let away = body.position() - Vec3::new(0.0, 2.0, 0.0);
        let distance = away.length().max(0.1);
        let nearness = (1.0 - distance / 15.0).max(0.0);
        let push = (away / distance + Vec3::new(0.0, 0.4, 0.0)) * (34.0 * nearness * nearness);
        body.set_linear_velocity(push);
    }
    Scene {
        world,
        steps: 400,
        crossings: Vec::new(),
        walled: Vec::new(),
    }
}

/// A mini nuke in a building, as the game shows it: a static tenement of
/// 100 by 200 by 80 cells, a shell two cells thick with a floor slab every
/// thirty cells, and 1100 pieces torn out of it, 900 crumbs of debris and
/// 200 chunks of up to 288 cells, blown out of a hole in its face at 50 to
/// 400 m/s, many of them into the building and the floor.
fn nuke(threads: u32) -> Scene {
    let mut world = world(threads);
    let dims = [100_u32, 200, 80];
    let mut ids = vec![0_u8; (dims[0] * dims[1] * dims[2]) as usize];
    for z in 0..dims[2] {
        for y in 0..dims[1] {
            for x in 0..dims[0] {
                let shell = x < 2 || z < 2 || x + 2 >= dims[0] || z + 2 >= dims[2];
                if shell || y % 30 < 2 {
                    ids[(x + dims[0] * (y + dims[1] * z)) as usize] = SOLID_ID;
                }
            }
        }
    }
    let handle = world.create_static_body();
    let body = world.static_body_mut(handle);
    body.set_transform(&Transform::new(Basis::IDENTITY, Vec3::new(-5.0, 0.0, -4.0)));
    body.add_box(&shape(dims, ids));
    let mut random = Lcg(47);
    let blast = Vec3::new(-5.5, 8.0, 0.0);
    let mut bodies = Vec::new();
    for index in 0..1100 {
        let position = blast
            + Vec3::new(
                random.range(-3.0, 0.0),
                random.range(-3.0, 3.0),
                random.range(-3.0, 3.0),
            );
        let rotation = rotation(&mut random);
        let added = if index < 900 {
            let dims = [random.int(1, 4), random.int(1, 3), random.int(1, 4)];
            add_free(&mut world, &block(dims), position, rotation).inspect(|&handle| {
                world.rigid_body_mut(handle).set_debris(true);
            })
        } else {
            let dims = [random.int(4, 12), random.int(4, 8), random.int(2, 3)];
            add_free(&mut world, &chunk(&mut random, dims), position, rotation)
        };
        bodies.extend(added);
    }
    for handle in bodies {
        let away = world.rigid_body(handle).position() - blast;
        let direction = (away
            + Vec3::new(
                random.range(-1.0, 1.0),
                random.range(-1.0, 1.0),
                random.range(-1.0, 1.0),
            ))
        .normalize();
        let body = world.rigid_body_mut(handle);
        body.set_linear_velocity(direction * random.range(50.0, 400.0));
        body.set_angular_velocity(Vec3::new(
            random.range(-30.0, 30.0),
            random.range(-30.0, 30.0),
            random.range(-30.0, 30.0),
        ));
    }
    Scene {
        world,
        steps: 300,
        crossings: Vec::new(),
        walled: Vec::new(),
    }
}

/// Pairs of thin wall slabs, two metres square and two cells thick, thrown
/// face first at each other in mid air at 10 to 68 m/s closing speed, and
/// ragged chunks thrown at a static wall two cells thick.
fn wall_crash(threads: u32) -> Scene {
    let mut world = world(threads);
    world.set_gravity(Vec3::new(0.0, 0.0, 0.0));
    let mut random = Lcg(23);
    let mut crossings = Vec::new();
    for index in 0..30 {
        let speed = 5.0 + index as f32;
        let x = -14.0 + (index % 10) as f32 * 3.0;
        let y = 2.0 + (index / 10) as f32 * 3.0;
        let tilt = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), random.range(-0.3, 0.3));
        let slab = block([20, 20, 2]);
        let near = add(&mut world, &slab, Vec3::new(x, y, -10.0), tilt);
        let far = add(&mut world, &slab, Vec3::new(x, y, 10.0), Quat::IDENTITY);
        world
            .rigid_body_mut(near)
            .set_linear_velocity(Vec3::new(0.0, 0.0, speed));
        world
            .rigid_body_mut(far)
            .set_linear_velocity(Vec3::new(0.0, 0.0, -speed));
        crossings.push((near, far, Vec3::new(0.0, 0.0, 1.0)));
    }
    add_static(&mut world, [2, 60, 300], Vec3::new(0.0, 0.0, -15.0));
    let mut walled = Vec::new();
    for index in 0..40 {
        let dims = [random.int(2, 6), random.int(3, 8), random.int(3, 8)];
        let position = Vec3::new(-8.0, 0.5 + (index % 5) as f32, -12.0 + (index / 5) as f32);
        let rotation = rotation(&mut random);
        let Some(handle) = add_free(&mut world, &chunk(&mut random, dims), position, rotation)
        else {
            continue;
        };
        world.rigid_body_mut(handle).set_linear_velocity(Vec3::new(
            20.0 + index as f32 * 2.0,
            0.0,
            0.0,
        ));
        walled.push(handle);
    }
    Scene {
        world,
        steps: 240,
        crossings,
        walled,
    }
}

/// A six storey building of large wall and floor slabs, each storey four
/// walls four metres by three and two cells thick under a floor slab, with
/// 800 crumbs inside, knocked loose at up to 15 m/s so that it collapses.
fn collapse(threads: u32) -> Scene {
    let mut world = world(threads);
    let mut random = Lcg(31);
    let mut bodies = Vec::new();
    for storey in 0..6 {
        let base = storey as f32 * 3.2;
        let walls = [
            ([40, 30, 2], Vec3::new(-2.0, base, -2.0)),
            ([40, 30, 2], Vec3::new(-2.0, base, 1.8)),
            ([2, 30, 36], Vec3::new(-2.0, base, -1.8)),
            ([2, 30, 36], Vec3::new(1.8, base, -1.8)),
        ];
        for (dims, position) in walls {
            bodies.push(add(&mut world, &block(dims), position, Quat::IDENTITY));
        }
        bodies.push(add(
            &mut world,
            &block([40, 2, 40]),
            Vec3::new(-2.0, base + 3.0, -2.0),
            Quat::IDENTITY,
        ));
    }
    for _ in 0..800 {
        let dims = [random.int(1, 4), random.int(1, 3), random.int(1, 4)];
        let position = Vec3::new(
            random.range(-1.6, 1.4),
            random.int(0, 5) as f32 * 3.2 + random.range(0.4, 2.6),
            random.range(-1.6, 1.4),
        );
        let rotation = rotation(&mut random);
        if let Some(handle) = add_free(&mut world, &block(dims), position, rotation) {
            world.rigid_body_mut(handle).set_debris(true);
            bodies.push(handle);
        }
    }
    for handle in bodies {
        let velocity = Vec3::new(
            random.range(-15.0, 15.0),
            random.range(-5.0, 10.0),
            random.range(-15.0, 15.0),
        );
        world.rigid_body_mut(handle).set_linear_velocity(velocity);
    }
    Scene {
        world,
        steps: 600,
        crossings: Vec::new(),
        walled: Vec::new(),
    }
}

/// A hollow storey of a building: four walls and a floor two cells thick,
/// open on top, with a doorway in one wall.
fn storey(dims: [u32; 3]) -> Cuboid {
    let mut ids = vec![0_u8; (dims[0] * dims[1] * dims[2]) as usize];
    for z in 0..dims[2] {
        for y in 0..dims[1] {
            for x in 0..dims[0] {
                let wall = x < 2 || z < 2 || x + 2 >= dims[0] || z + 2 >= dims[2];
                let doorway = z < 2 && x > dims[0] / 3 && x < dims[0] / 2 && y > 1 && y < 22;
                if (y < 2 || wall) && !doorway {
                    ids[(x + dims[0] * (y + dims[1] * z)) as usize] = SOLID_ID;
                }
            }
        }
    }
    shape(dims, ids)
}

/// Eight hollow storeys of 60 by 30 by 50 cells, about 20 000 solid cells
/// each, dropped tumbling onto the floor and onto each other, as the large
/// pieces a building breaks into.
fn hulks(threads: u32) -> Scene {
    let mut world = world(threads);
    let mut random = Lcg(41);
    let piece = storey([60, 30, 50]);
    for index in 0..8 {
        let position = Vec3::new(
            random.range(-4.0, 4.0),
            1.0 + index as f32 * 7.0,
            random.range(-4.0, 4.0),
        );
        let tilt = Quat::from_axis_angle(
            Vec3::new(random.range(-1.0, 1.0), 1.0, random.range(-1.0, 1.0)).normalize(),
            random.range(-0.6, 0.6),
        );
        if let Some(handle) = add_free(&mut world, &piece, position, tilt) {
            world.rigid_body_mut(handle).set_linear_velocity(Vec3::new(
                random.range(-3.0, 3.0),
                0.0,
                random.range(-3.0, 3.0),
            ));
        }
    }
    Scene {
        world,
        steps: 600,
        crossings: Vec::new(),
        walled: Vec::new(),
    }
}

/// Thin slabs, two metres square and two cells thick, spinning at 15 to 44
/// rad/s while drifting at 3 m/s into the static wall two cells thick, and
/// thin rods a cell thick falling at 25 m/s onto the floor while spinning
/// at 30 rad/s: the edges of both sweep far more than a cell per step.
fn spinners(threads: u32) -> Scene {
    let mut world = world(threads);
    add_static(&mut world, [2, 60, 300], Vec3::new(0.0, 0.0, -15.0));
    let mut random = Lcg(53);
    let mut walled = Vec::new();
    for index in 0..30 {
        let position = Vec3::new(
            -4.0,
            1.5 + (index % 3) as f32 * 1.4,
            -13.0 + index as f32 * 0.9,
        );
        let Some(handle) = add_free(
            &mut world,
            &block([20, 2, 20]),
            position,
            rotation(&mut random),
        ) else {
            continue;
        };
        let body = world.rigid_body_mut(handle);
        body.set_linear_velocity(Vec3::new(3.0, 0.0, 0.0));
        body.set_angular_velocity(Vec3::new(0.0, 0.0, 15.0 + index as f32));
        walled.push(handle);
    }
    for index in 0..30 {
        let position = Vec3::new(
            5.0 + (index % 6) as f32,
            4.0,
            -5.0 + (index / 6) as f32 * 2.0,
        );
        if let Some(handle) = add_free(
            &mut world,
            &block([1, 6, 1]),
            position,
            rotation(&mut random),
        ) {
            let body = world.rigid_body_mut(handle);
            body.set_linear_velocity(Vec3::new(0.0, -25.0, 0.0));
            body.set_angular_velocity(Vec3::new(30.0, 0.0, 10.0));
        }
    }
    Scene {
        world,
        steps: 300,
        crossings: Vec::new(),
        walled,
    }
}

/// Twenty towers of ten blocks each, which must stand and fall asleep.
fn towers(threads: u32) -> Scene {
    let mut world = world(threads);
    for tower in 0..20 {
        let x = -10.0 + (tower % 5) as f32 * 4.0;
        let z = -6.0 + (tower / 5) as f32 * 4.0;
        for level in 0..10 {
            add(
                &mut world,
                &block([8, 6, 8]),
                Vec3::new(x, 0.005 + level as f32 * 0.605, z),
                Quat::IDENTITY,
            );
        }
    }
    Scene {
        world,
        steps: 600,
        crossings: Vec::new(),
        walled: Vec::new(),
    }
}

/// The world position of the centre of every solid cell of a body, with the
/// cell flags.
fn cells(world: &World, handle: RigidHandle) -> Vec<(Vec3, u8)> {
    let body = world.rigid_body(handle);
    let mut result = Vec::new();
    for shape in body.boxes() {
        let Some(voxels) = &shape.voxels else {
            continue;
        };
        let to_world = body.transform().compose(&shape.transform);
        let dims = voxels.dims();
        for z in 0..dims[2] as i32 {
            for y in 0..dims[1] as i32 {
                for x in 0..dims[0] as i32 {
                    let flags = voxels.flags_at(x, y, z);
                    if flags & SOLID != 0 {
                        result.push((to_world.transform_point(voxels.cell_center(x, y, z)), flags));
                    }
                }
            }
        }
    }
    result
}

/// Whether a world point lies at least `depth` metres inside a solid cell of
/// a body, measured along the cell's axes.
fn inside(world: &World, handle: RigidHandle, point: Vec3, depth: f32) -> bool {
    let body = world.rigid_body(handle);
    body.boxes().iter().any(|shape| {
        let Some(voxels) = &shape.voxels else {
            return false;
        };
        let local = body
            .transform()
            .compose(&shape.transform)
            .inverse_orthonormal()
            .transform_point(point);
        let [x, y, z] = voxels.cell_of(local);
        if voxels.flags_at(x, y, z) & SOLID == 0 {
            return false;
        }
        let offset = local - voxels.cell_center(x, y, z);
        let margin = voxels.size() * 0.5 - depth;
        offset.x.abs() <= margin && offset.y.abs() <= margin && offset.z.abs() <= margin
    })
}

/// Tells whether a cell centre of either body lies more than a third of a
/// cell inside a solid cell of the other.
fn overlaps(world: &World, a: RigidHandle, b: RigidHandle) -> bool {
    cells(world, a)
        .iter()
        .any(|&(point, _)| inside(world, b, point, CELL / 3.0))
        || cells(world, b)
            .iter()
            .any(|&(point, _)| inside(world, a, point, CELL / 3.0))
}

/// Counts pairs of rigid bodies that are deeply interpenetrating, as
/// [`overlaps`] tells, leaving out pairs with debris, which collides with the
/// world alone.
fn interpenetrating(world: &World) -> u32 {
    let handles = world.ordered_rigid_bodies();
    let spheres: Vec<(Vec3, f32)> = handles
        .iter()
        .map(|&handle| bounds(world, handle))
        .collect();
    let mut count = 0;
    for a in 0..handles.len() {
        for b in a + 1..handles.len() {
            let reach = spheres[a].1 + spheres[b].1;
            let debris =
                world.rigid_body(handles[a]).debris() || world.rigid_body(handles[b]).debris();
            if !debris
                && (spheres[a].0 - spheres[b].0).length() <= reach
                && overlaps(world, handles[a], handles[b])
            {
                count += 1;
            }
        }
    }
    count
}

/// The checks of a finished scene.
#[derive(Default)]
struct Checks {
    /// Thrown pairs that sank deep into each other at some step.
    tunnelled: u32,
    /// Thrown pairs that ended on each other's side, passing or through.
    crossed: u32,
    /// Bodies that went through the face of the static wall, or cut more
    /// than a third of a cell into it, not over or around it.
    through_wall: u32,
    /// Bodies below the floor.
    through_floor: u32,
    /// Pairs of bodies left interpenetrating.
    overlapping: u32,
    /// Pairs of bodies interpenetrating before the first step.
    overlapping_at_start: u32,
    /// A hash of the final poses of every body, equal across thread counts
    /// when the simulation is deterministic.
    checksum: u64,
}

/// Inspects a finished scene; `tunnelled` and `through_wall` are counted
/// while it runs.
fn check(scene: &Scene, (tunnelled, through_wall): (u32, u32)) -> Checks {
    let world = &scene.world;
    let centre = |handle: RigidHandle| {
        let body = world.rigid_body(handle);
        body.transform()
            .transform_point(body.boxes()[0].transform.origin)
    };
    Checks {
        tunnelled,
        crossed: scene
            .crossings
            .iter()
            .filter(|&&(near, far, axis)| centre(near).dot(axis) > centre(far).dot(axis))
            .count() as u32,
        through_wall,
        through_floor: world
            .ordered_rigid_bodies()
            .iter()
            .filter(|&&handle| {
                let point = centre(handle);
                point.y < -0.35 && point.x.abs() < 59.0 && point.z.abs() < 59.0
            })
            .count() as u32,
        overlapping: interpenetrating(world),
        overlapping_at_start: 0,
        checksum: world
            .ordered_rigid_bodies()
            .iter()
            .fold(0_u64, |hash, &handle| {
                let body = world.rigid_body(handle);
                let position = body.position();
                let rotation = body.rotation();
                [
                    position.x, position.y, position.z, rotation.x, rotation.y, rotation.z,
                    rotation.w,
                ]
                .iter()
                .fold(hash, |hash, value| {
                    (hash ^ u64::from(value.to_bits())).wrapping_mul(0x0100_0000_01B3)
                })
            }),
    }
}

/// The median of some numbers.
fn median(values: &mut [f64]) -> f64 {
    values.sort_by(f64::total_cmp);
    values.get(values.len() / 2).copied().unwrap_or(0.0)
}

/// Tells whether a body thrown at the static wall of the wall scene, from
/// `from` to `to`, its centres before and after a step, went from in front
/// of the wall to behind it through its face: the wall stands from 0 to
/// 0.2 m along x, 6 m high and 30 m wide.
fn went_through_wall(from: Vec3, to: Vec3) -> bool {
    let middle = (from + to) * 0.5;
    from.x < 0.0 && to.x > 0.2 && middle.y < 6.0 && middle.z.abs() < 15.0
}

/// Tells whether a cell of a body lies more than a third of a cell inside the
/// static wall of the wall scenes, which stands from 0 to 0.2 m along x, 6 m
/// high and 30 m wide: a body that cuts into or through the wall does.
fn in_wall(world: &World, handle: RigidHandle) -> bool {
    let depth = CELL / 3.0;
    cells(world, handle).iter().any(|&(point, _)| {
        point.x > depth
            && point.x < 0.2 - depth
            && point.y > depth
            && point.y < 6.0 - depth
            && point.z.abs() < 15.0 - depth
    })
}

/// Tells whether two slabs thrown at each other along `axis` went from more
/// than a slab's thickness apart on one side, at `before`, their centres
/// then, to more than that on the other side within one step, while facing
/// each other, their centres less than 1.8 m apart across the axis.
fn passed_through(
    world: &World,
    (a, b): (RigidHandle, RigidHandle),
    before: (Vec3, Vec3),
    axis: Vec3,
) -> bool {
    let thickness = 2.0 * CELL;
    let (center_a, _) = bounds(world, a);
    let (center_b, _) = bounds(world, b);
    let offset = center_b - center_a;
    let across = offset - axis * offset.dot(axis);
    (before.1 - before.0).dot(axis) > thickness
        && offset.dot(axis) < -thickness
        && across.length() < 1.8
}

/// Runs one scene `repeats` times and prints its timings and checks.
fn run(name: &str, build: Builder, options: &Options) {
    let mut steps = Vec::new();
    let mut phases: [Vec<f64>; 7] = Default::default();
    let mut totals = Vec::new();
    let mut checks = Checks::default();
    let mut points = 0;
    let mut awake = 0u64;
    let mut touching = 0u64;
    for _ in 0..options.repeats {
        let mut scene = build(options.threads);
        let at_start = interpenetrating(&scene.world);
        let mut sunk = vec![false; scene.crossings.len()];
        let mut breached = vec![false; scene.walled.len()];
        let mut total = 0.0;
        for _ in 0..scene.steps {
            let before: Vec<(Vec3, Vec3)> = scene
                .crossings
                .iter()
                .map(|&(a, b, _)| (bounds(&scene.world, a).0, bounds(&scene.world, b).0))
                .collect();
            let walled_before: Vec<Vec3> = scene
                .walled
                .iter()
                .map(|&handle| bounds(&scene.world, handle).0)
                .collect();
            let mark = Instant::now();
            scene.world.step();
            let elapsed = mark.elapsed().as_secs_f64() * 1000.0;
            total += elapsed;
            steps.push(elapsed);
            for ((flag, &(a, b, axis)), &centres) in
                sunk.iter_mut().zip(&scene.crossings).zip(&before)
            {
                *flag = *flag
                    || overlaps(&scene.world, a, b)
                    || passed_through(&scene.world, (a, b), centres, axis);
            }
            for ((flag, &handle), &from) in
                breached.iter_mut().zip(&scene.walled).zip(&walled_before)
            {
                *flag = *flag
                    || went_through_wall(from, bounds(&scene.world, handle).0)
                    || in_wall(&scene.world, handle);
            }
            let timings = scene.world.timings();
            for (list, value) in phases.iter_mut().zip([
                timings.broad_phase_ms,
                timings.pairs_ms,
                timings.collide_ms,
                timings.prepare_ms + timings.solve_ms + timings.store_ms,
                timings.continuous_ms,
                timings.finish_ms - timings.continuous_ms,
                timings.sleep_ms,
            ]) {
                list.push(value);
            }
            points = points.max(scene.world.stats().contact_points);
            awake += u64::from(scene.world.stats().awake_bodies);
            touching += u64::from(scene.world.stats().touching_contacts);
        }
        totals.push(total);
        checks = check(
            &scene,
            (
                sunk.iter().filter(|&&flag| flag).count() as u32,
                breached.iter().filter(|&&flag| flag).count() as u32,
            ),
        );
        checks.overlapping_at_start = at_start;
    }
    let mut sorted = steps.clone();
    sorted.sort_by(f64::total_cmp);
    let p95 = sorted.get(sorted.len() * 95 / 100).copied().unwrap_or(0.0);
    let worst = sorted.last().copied().unwrap_or(0.0);
    let names = [
        "broad", "pairs", "collide", "solve", "ccd", "events", "sleep",
    ];
    let phase_text: Vec<String> = names
        .iter()
        .zip(phases.iter_mut())
        .map(|(name, values)| {
            let mean = values.iter().sum::<f64>() / values.len().max(1) as f64;
            format!("{name} {mean:.3}")
        })
        .collect();
    println!(
        "{name:<13} total {:>8.1} ms  step median {:.3} p95 {:.3} max {:.3} ms  peak points {points}  mean awake {} touching {}",
        median(&mut totals),
        median(&mut steps),
        p95,
        worst,
        awake / steps.len().max(1) as u64,
        touching / steps.len().max(1) as u64
    );
    println!("              mean ms: {}", phase_text.join("  "));
    println!(
        "              tunnelled {}  crossed {}  through wall {}  through floor {}  overlapping pairs {} (at start {})  checksum {:016x}",
        checks.tunnelled,
        checks.crossed,
        checks.through_wall,
        checks.through_floor,
        checks.overlapping,
        checks.overlapping_at_start,
        checks.checksum
    );
}

/// Runs the scenes named on the command line, or all of them.
fn main() {
    let options = options();
    let scenes: [(&str, Builder); 8] = [
        ("nuke", nuke),
        ("pile", pile),
        ("debris_burst", debris_burst),
        ("wall_crash", wall_crash),
        ("collapse", collapse),
        ("hulks", hulks),
        ("spinners", spinners),
        ("towers", towers),
    ];
    println!("threads {} repeats {}", options.threads, options.repeats);
    for (name, build) in scenes {
        if options.scene.is_empty() || options.scene == name {
            run(name, build, &options);
        }
    }
}
