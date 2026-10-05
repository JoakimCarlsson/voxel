//! The gas solver: pressure and viscosity between smoke particles and the
//! stirring of movers, run on a sorted spatial hash.

use voxel_document::Gas;
use voxel_math::{Basis, Transform, Vec3, clamp, max};

use crate::emitter::EmitterHandle;
use crate::particle::ParticleMover;
use crate::random::{mix_bits, unit_random};
use crate::sim::safe_normalize;

/// The offset that makes grid cell coordinates non negative in a key.
const KEY_OFFSET: i64 = 1 << 20;
/// The mask of one packed coordinate.
const KEY_MASK: u64 = (1 << 21) - 1;
/// How far beyond its extents a mover stirs gas, as a multiple.
const MOVER_REACH: f32 = 1.5;
/// How fast a mover drags gas along.
const MOVER_WAKE_RATE: f32 = 6.0;

/// A gas body index keyed by its spatial hash cell.
#[derive(Clone, Copy)]
struct GasEntry {
    /// The packed cell.
    key: u64,
    /// The index of the body.
    index: usize,
}

/// A particle's world space state while the gas solver runs.
pub(crate) struct GasBody {
    /// The emitter that owns the particle.
    pub emitter: EmitterHandle,
    /// The index of the particle in the emitter.
    pub particle: usize,
    /// The seed of the particle.
    pub seed: u32,
    /// The gas settings of the particle's effect.
    pub gas: Gas,
    /// The emitter pose when the particle is local to it.
    pub to_world: Option<Transform>,
    /// World position.
    pub position: Vec3,
    /// World velocity.
    pub velocity: Vec3,
    /// World size.
    pub size: f32,
    /// Seconds of one substep.
    pub step: f32,
}

/// Reusable buffers for the gas solver.
#[derive(Default)]
pub(crate) struct GasScratch {
    /// The bodies of the current substep.
    pub bodies: Vec<GasBody>,
    /// The spatial hash.
    entries: Vec<GasEntry>,
    /// The accumulated push of each body.
    push: Vec<Vec3>,
    /// The accumulated velocity blend of each body.
    blend: Vec<Vec3>,
    /// The accumulated weight of each body.
    weight: Vec<f32>,
}

/// Packs three integer cell coordinates into one 63 bit spatial hash key.
fn gas_key(x: i64, y: i64, z: i64) -> u64 {
    let pack = |value: i64| (value + KEY_OFFSET) as u64 & KEY_MASK;
    pack(x) | (pack(y) << 21) | (pack(z) << 42)
}

/// Returns the integer grid cell containing `position` for cell size `reach`.
fn gas_cell(position: Vec3, reach: f32) -> [i64; 3] {
    [
        (position.x / reach).floor() as i64,
        (position.y / reach).floor() as i64,
        (position.z / reach).floor() as i64,
    ]
}

/// Returns the unit direction pushing `body` away from `other`, a seeded random
/// one when they coincide.
fn separation(body: &GasBody, other: &GasBody, offset: Vec3) -> Vec3 {
    let size = offset.length();
    if size > 1e-6 {
        return offset / size;
    }
    let mixed = mix_bits(body.seed ^ mix_bits(other.seed));
    safe_normalize(
        Vec3::new(
            unit_random(mixed, 1) - 0.5,
            unit_random(mixed, 2) - 0.5,
            unit_random(mixed, 3) - 0.5,
        ),
        Vec3::new(0.0, 1.0, 0.0),
    )
}

impl GasScratch {
    /// Accumulates pairwise push, velocity blend and weight for overlapping gas
    /// bodies using a sorted spatial hash.
    fn accumulate_pressure(&mut self) {
        let mut reach = 0.0_f32;
        for body in &self.bodies {
            reach = max(reach, body.size * body.gas.spacing);
        }
        if reach <= 0.0 {
            return;
        }
        self.entries.clear();
        for (index, body) in self.bodies.iter().enumerate() {
            let cell = gas_cell(body.position, reach);
            self.entries.push(GasEntry {
                key: gas_key(cell[0], cell[1], cell[2]),
                index,
            });
        }
        self.entries.sort_by_key(|entry| entry.key);
        for entry in &self.entries {
            let body = &self.bodies[entry.index];
            let cell = gas_cell(body.position, reach);
            for dz in -1..=1_i64 {
                for dy in -1..=1_i64 {
                    for dx in -1..=1_i64 {
                        let key = gas_key(cell[0] + dx, cell[1] + dy, cell[2] + dz);
                        let first = self
                            .entries
                            .partition_point(|candidate| candidate.key < key);
                        for next in self.entries[first..]
                            .iter()
                            .take_while(|next| next.key == key)
                        {
                            if next.index == entry.index {
                                continue;
                            }
                            let other = &self.bodies[next.index];
                            let offset = body.position - other.position;
                            let range = 0.5 * (body.size + other.size) * body.gas.spacing;
                            let distance = offset.length();
                            if range <= 0.0 || distance >= range {
                                continue;
                            }
                            let overlap = 1.0 - (distance / range);
                            self.push[entry.index] += separation(body, other, offset) * overlap;
                            self.blend[entry.index] += (other.velocity - body.velocity) * overlap;
                            self.weight[entry.index] += overlap;
                        }
                    }
                }
            }
        }
    }

    /// Applies pressure, viscosity and mover stirring to every body.
    pub(crate) fn resolve(&mut self, movers: &[ParticleMover]) {
        let count = self.bodies.len();
        self.push.clear();
        self.push.resize(count, Vec3::ZERO);
        self.blend.clear();
        self.blend.resize(count, Vec3::ZERO);
        self.weight.clear();
        self.weight.resize(count, 0.0);
        self.accumulate_pressure();
        for index in 0..count {
            let push = self.push[index];
            let blend_sum = self.blend[index];
            let weight = self.weight[index];
            let body = &mut self.bodies[index];
            body.velocity += push * (body.gas.pressure * body.step);
            if weight > 0.0 {
                let blend = clamp(body.gas.viscosity * body.step * 10.0, 0.0, 1.0);
                body.velocity += blend_sum * (blend / weight);
            }
            for mover in movers {
                stir(body, mover);
            }
        }
    }
}

/// Pushes a gas body with a moving box, adding surface velocity and moving it
/// out when it penetrates.
fn stir(body: &mut GasBody, mover: &ParticleMover) {
    let rotation = Basis::new(
        safe_normalize(mover.transform.basis.x, Vec3::new(1.0, 0.0, 0.0)),
        safe_normalize(mover.transform.basis.y, Vec3::new(0.0, 1.0, 0.0)),
        safe_normalize(mover.transform.basis.z, Vec3::new(0.0, 0.0, 1.0)),
    );
    let local = rotation.transposed() * (body.position - mover.transform.origin);
    let extent = mover.half_extents;
    let closest = Vec3::new(
        clamp(local.x, -extent.x, extent.x),
        clamp(local.y, -extent.y, extent.y),
        clamp(local.z, -extent.z, extent.z),
    );
    let radius = body.size * 0.5;
    let reach = max(max(extent.x, extent.y), extent.z) * MOVER_REACH + radius;
    let outside = local - closest;
    let distance = outside.length();
    if distance > reach {
        return;
    }
    let arm = rotation * closest;
    let surface_velocity = mover.velocity + mover.angular_velocity.cross(arm);
    let strength = body.gas.stir;
    let weight = 1.0 - (distance / reach);
    let wake = clamp(strength * weight * body.step * MOVER_WAKE_RATE, 0.0, 1.0);
    body.velocity = body.velocity.lerp(surface_velocity, wake);
    if distance >= radius {
        return;
    }
    let normal = if distance > 1e-6 {
        outside / distance
    } else {
        let depth = extent - local.abs();
        if depth.x <= depth.y && depth.x <= depth.z {
            Vec3::new(if local.x < 0.0 { -1.0 } else { 1.0 }, 0.0, 0.0)
        } else if depth.y <= depth.z {
            Vec3::new(0.0, if local.y < 0.0 { -1.0 } else { 1.0 }, 0.0)
        } else {
            Vec3::new(0.0, 0.0, if local.z < 0.0 { -1.0 } else { 1.0 })
        }
    };
    let face = if distance > 1e-6 {
        closest
    } else {
        Vec3::new(
            if normal.x != 0.0 {
                normal.x * extent.x
            } else {
                local.x
            },
            if normal.y != 0.0 {
                normal.y * extent.y
            } else {
                local.y
            },
            if normal.z != 0.0 {
                normal.z * extent.z
            } else {
                local.z
            },
        )
    };
    let world_normal = rotation * normal;
    body.position = mover.transform.origin + (rotation * face) + (world_normal * radius);
    let into = (body.velocity - surface_velocity).dot(world_normal);
    if into < 0.0 {
        body.velocity -= world_normal * (into * strength);
    }
}
