//! Builders shared by the voxel shape tests.

use std::sync::Arc;

use voxel_math::{Basis, Transform, Vec3};
use voxel_physics::World;
use voxel_physics::body::RigidHandle;
use voxel_physics::material::Material;
use voxel_physics::shape::Cuboid;
use voxel_physics::voxels::{PALETTE_SIZE, VoxelCollision};

/// The palette id the tests fill cells with.
pub const SOLID_ID: u8 = 60;

/// The edge of a cell in metres.
pub const CELL: f32 = 0.1;

/// Which palette ids are solid: everything from 9 up, as in the engine.
pub fn physical() -> [bool; PALETTE_SIZE] {
    let mut table = [false; PALETTE_SIZE];
    for solid in table.iter_mut().skip(9) {
        *solid = true;
    }
    table
}

/// The material table every test shape uses.
pub fn materials() -> Vec<Material> {
    vec![Material::default(); PALETTE_SIZE]
}

/// Builds the collision data of a grid of palette ids.
pub fn collision(dims: [u32; 3], ids: Vec<u8>) -> VoxelCollision {
    VoxelCollision::new(dims, CELL, ids, &physical(), &materials())
}

/// Wraps collision data in a shape whose box starts at the body origin.
pub fn shape_of(voxels: VoxelCollision) -> Cuboid {
    let center = voxels.half_extents();
    Cuboid::from_voxels(Arc::new(voxels), Transform::new(Basis::IDENTITY, center))
}

/// A solid cube of `n` cells along each edge.
pub fn solid_cube(n: u32) -> Cuboid {
    shape_of(collision([n, n, n], vec![SOLID_ID; (n * n * n) as usize]))
}

/// A hollow room of `n` cells along each edge with walls two cells thick.
pub fn hollow_room(dims: [u32; 3]) -> Cuboid {
    let mut ids = vec![0_u8; (dims[0] * dims[1] * dims[2]) as usize];
    for z in 0..dims[2] {
        for y in 0..dims[1] {
            for x in 0..dims[0] {
                let wall = x < 2
                    || y < 2
                    || z < 2
                    || x + 2 >= dims[0]
                    || y + 2 >= dims[1]
                    || z + 2 >= dims[2];
                if wall {
                    ids[(x + dims[0] * (y + dims[1] * z)) as usize] = SOLID_ID;
                }
            }
        }
    }
    shape_of(collision(dims, ids))
}

/// A world with a static floor of voxels whose top face is at height zero and
/// which reaches 30 m each way from the origin.
pub fn world_with_floor() -> World {
    let mut world = World::new();
    let floor = world.create_static_body();
    let body = world.static_body_mut(floor);
    body.set_transform(&Transform::new(
        Basis::IDENTITY,
        Vec3::new(-15.0, -0.4, -15.0),
    ));
    body.add_box(&shape_of(collision(
        [300, 4, 300],
        vec![SOLID_ID; 300 * 4 * 300],
    )));
    world
}

/// Adds a rigid body with one shape at a position and returns its handle.
pub fn add_body(world: &mut World, shape: &Cuboid, position: Vec3) -> RigidHandle {
    let handle = world.create_rigid_body();
    let body = world.rigid_body_mut(handle);
    body.add_box(shape);
    body.set_position(position);
    handle
}

/// Steps a world a number of times.
pub fn run(world: &mut World, steps: u32) {
    for _ in 0..steps {
        world.step();
    }
}

/// A pseudo random number generator that gives the same sequence everywhere.
pub struct Lcg(pub u32);

impl Lcg {
    /// The next number in `[0, 1)`.
    pub fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.0 >> 8) as f32 / 16_777_216.0
    }
}
