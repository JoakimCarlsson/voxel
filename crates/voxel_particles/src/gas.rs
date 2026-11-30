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
    ///
    /// A body is stirred by the movers that can reach it, in the order they
    /// were given, which is what stirring it with every mover in turn does:
    /// the movers are sorted into blocks of space first, so thousands of
    /// pieces of debris cost a body the few that are near it.
    pub(crate) fn resolve(&mut self, movers: &[ParticleMover]) {
        let count = self.bodies.len();
        self.push.clear();
        self.push.resize(count, Vec3::ZERO);
        self.blend.clear();
        self.blend.resize(count, Vec3::ZERO);
        self.weight.clear();
        self.weight.resize(count, 0.0);
        self.accumulate_pressure();
        let largest = self
            .bodies
            .iter()
            .fold(0.0_f32, |largest, body| max(largest, body.size * 0.5));
        let near = MoverBlocks::new(movers, largest);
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
            near.stir(body, movers);
        }
    }
}

/// Metres along a side of the blocks of space movers are sorted into.
const MOVER_BLOCK: f32 = 4.0;

/// Most blocks a mover is listed in; one that reaches further is kept in a
/// list of its own that every body looks at.
const MOVER_BLOCK_LIMIT: i64 = 64;

/// Which movers can reach into each block of space.
struct MoverBlocks {
    /// The movers that can reach into each block, by the block's key, in the
    /// order the movers were given.
    blocks: std::collections::HashMap<u64, Vec<u32>>,
    /// The movers that reach into too many blocks to be listed in each, in
    /// the order the movers were given.
    wide: Vec<u32>,
    /// The frame of each mover.
    frames: Vec<MoverFrame>,
}

impl MoverBlocks {
    /// Sorts movers by where they can reach a body of at most `radius`. A
    /// mover reaches no further from its middle than the corner of its box,
    /// its stirring reach and the radius of the body together.
    fn new(movers: &[ParticleMover], radius: f32) -> Self {
        let mut blocks: std::collections::HashMap<u64, Vec<u32>> = std::collections::HashMap::new();
        let mut wide = Vec::new();
        for (index, mover) in movers.iter().enumerate() {
            let extent = mover.half_extents;
            let scale = max(
                max(
                    mover.transform.basis.x.length(),
                    mover.transform.basis.y.length(),
                ),
                max(mover.transform.basis.z.length(), 1.0),
            );
            let reach = (extent.length() * scale
                + max(max(extent.x, extent.y), extent.z) * MOVER_REACH
                + radius)
                * 1.01
                + 0.01;
            let middle = mover.transform.origin;
            let low = gas_cell(middle - Vec3::new(reach, reach, reach), MOVER_BLOCK);
            let high = gas_cell(middle + Vec3::new(reach, reach, reach), MOVER_BLOCK);
            let covered = (high[0] - low[0] + 1) * (high[1] - low[1] + 1) * (high[2] - low[2] + 1);
            if !reach.is_finite() || covered > MOVER_BLOCK_LIMIT || covered <= 0 {
                wide.push(index as u32);
                continue;
            }
            for z in low[2]..=high[2] {
                for y in low[1]..=high[1] {
                    for x in low[0]..=high[0] {
                        blocks
                            .entry(gas_key(x, y, z))
                            .or_default()
                            .push(index as u32);
                    }
                }
            }
        }
        Self {
            blocks,
            wide,
            frames: movers.iter().map(MoverFrame::of).collect(),
        }
    }

    /// The movers that can reach a point, in the order they were given.
    fn at(&self, position: Vec3) -> &[u32] {
        let cell = gas_cell(position, MOVER_BLOCK);
        self.blocks
            .get(&gas_key(cell[0], cell[1], cell[2]))
            .map_or(&[], Vec::as_slice)
    }

    /// Stirs a body with every mover that can reach it, in the order the
    /// movers were given. A mover that moves the body may bring it within
    /// reach of others, so the movers near the body are looked up again from
    /// where it now is, and the stirring goes on with the movers after that
    /// one.
    fn stir(&self, body: &mut GasBody, movers: &[ParticleMover]) {
        let mut near = self.at(body.position);
        let (mut next_near, mut next_wide) = (0, 0);
        loop {
            let index = match (near.get(next_near), self.wide.get(next_wide)) {
                (Some(&listed), Some(&wide)) if wide < listed => {
                    next_wide += 1;
                    wide
                }
                (Some(&listed), _) => {
                    next_near += 1;
                    listed
                }
                (None, Some(&wide)) => {
                    next_wide += 1;
                    wide
                }
                (None, None) => return,
            };
            let before = gas_cell(body.position, MOVER_BLOCK);
            stir(body, &movers[index as usize], &self.frames[index as usize]);
            if gas_cell(body.position, MOVER_BLOCK) != before {
                near = self.at(body.position);
                next_near = near.partition_point(|&listed| listed <= index);
            }
        }
    }
}

/// The axes of a mover's box at unit length, and the furthest from its middle
/// that a point of the box lies. Worked out once for a mover and used for
/// every body it is tried against.
#[derive(Clone, Copy)]
struct MoverFrame {
    /// The axes of the box.
    rotation: Basis,
    /// Turns a direction of the world into the frame of the box.
    to_local: Basis,
    /// The distance from the middle of the box to its corner.
    corner: f32,
}

impl MoverFrame {
    /// The frame of a mover.
    fn of(mover: &ParticleMover) -> Self {
        let rotation = Basis::new(
            safe_normalize(mover.transform.basis.x, Vec3::new(1.0, 0.0, 0.0)),
            safe_normalize(mover.transform.basis.y, Vec3::new(0.0, 1.0, 0.0)),
            safe_normalize(mover.transform.basis.z, Vec3::new(0.0, 0.0, 1.0)),
        );
        Self {
            rotation,
            to_local: rotation.transposed(),
            corner: mover.half_extents.length(),
        }
    }
}

/// Pushes a gas body with a moving box, adding surface velocity and moving it
/// out when it penetrates. A gas whose `stir` is zero is left alone: movers
/// pass through it. A body further from the middle of the box than its
/// corner and the reach together is out of reach, which is told before
/// anything is turned into the frame of the box.
fn stir(body: &mut GasBody, mover: &ParticleMover, frame: &MoverFrame) {
    let strength = body.gas.stir;
    if strength <= 0.0 {
        return;
    }
    let extent = mover.half_extents;
    let offset = body.position - mover.transform.origin;
    let bound =
        (frame.corner + max(max(extent.x, extent.y), extent.z) * MOVER_REACH + body.size * 0.5)
            * 1.01;
    if offset.dot(offset) > bound * bound {
        return;
    }
    let rotation = frame.rotation;
    let local = frame.to_local * offset;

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

#[cfg(test)]
mod tests {
    //! Stirring with the movers near a body against stirring with them all.

    use super::*;
    use voxel_math::Quat;

    /// A number below `limit` from a seed, which it advances.
    fn next(seed: &mut u64, limit: u32) -> f32 {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 7;
        *seed ^= *seed << 17;
        (*seed % u64::from(limit)) as f32
    }

    /// A gas body at a point.
    fn body(position: Vec3, size: f32) -> GasBody {
        GasBody {
            emitter: EmitterHandle::default(),
            particle: 0,
            seed: 1,
            gas: Gas {
                enabled: true,
                ..Gas::default()
            },
            to_world: None,
            position,
            velocity: Vec3::new(0.3, -0.2, 0.1),
            size,
            step: 1.0 / 60.0,
        }
    }

    /// Bodies stirred by the movers the blocks name end where bodies stirred
    /// by every mover in turn end, bit for bit: among hundreds of small
    /// movers, large ones that every body looks at, and movers that push a
    /// body out of the block it was in.
    #[test]
    fn stirring_with_the_movers_nearby_is_stirring_with_all() {
        let mut seed = 0x0BAD_5EED_1234_5678_u64;
        let movers: Vec<ParticleMover> = (0..400)
            .map(|index| {
                let large = index % 57 == 0;
                let side = if large {
                    9.0
                } else {
                    0.1 + next(&mut seed, 12) * 0.1
                };
                let turn = Quat::from_axis_angle(
                    Vec3::new(0.3, 1.0, 0.2).normalize(),
                    next(&mut seed, 628) * 0.01,
                );
                ParticleMover {
                    transform: Transform::new(
                        turn.to_basis(),
                        Vec3::new(
                            next(&mut seed, 300) * 0.1 - 15.0,
                            next(&mut seed, 120) * 0.1 - 6.0,
                            next(&mut seed, 300) * 0.1 - 15.0,
                        ),
                    ),
                    half_extents: Vec3::new(side, side * 0.6, side * 0.8),
                    velocity: Vec3::new(next(&mut seed, 40) * 0.1 - 2.0, 1.0, 0.5),
                    angular_velocity: Vec3::new(0.0, next(&mut seed, 30) * 0.1, 0.4),
                }
            })
            .collect();
        let near = MoverBlocks::new(&movers, 1.3);
        assert!(!near.wide.is_empty() && near.wide.len() < 20);
        let mut moved = 0;
        for _ in 0..3000 {
            let position = Vec3::new(
                next(&mut seed, 3200) * 0.01 - 16.0,
                next(&mut seed, 1400) * 0.01 - 7.0,
                next(&mut seed, 3200) * 0.01 - 16.0,
            );
            let size = 0.2 + next(&mut seed, 24) * 0.1;
            let mut every = body(position, size);
            for mover in &movers {
                let unbounded = MoverFrame {
                    corner: f32::INFINITY,
                    ..MoverFrame::of(mover)
                };
                stir(&mut every, mover, &unbounded);
            }
            let mut nearby = body(position, size);
            near.stir(&mut nearby, &movers);
            assert_eq!(nearby.position, every.position);
            assert_eq!(nearby.velocity, every.velocity);
            moved += usize::from(every.position != position);
        }
        assert!(moved > 200, "only {moved} bodies were pushed out");
    }

    /// A gas that is not stirred is neither dragged nor pushed out by a box
    /// that moves through it, where one that is stirred is both.
    #[test]
    fn a_gas_with_no_stir_is_left_alone() {
        let mover = ParticleMover {
            transform: Transform::IDENTITY,
            half_extents: Vec3::new(1.0, 1.0, 1.0),
            velocity: Vec3::new(0.0, -9.0, 0.0),
            angular_velocity: Vec3::ZERO,
        };
        let frame = MoverFrame::of(&mover);
        let inside = Vec3::new(0.2, 0.1, 0.0);
        let mut stirred = body(inside, 0.5);
        stir(&mut stirred, &mover, &frame);
        assert_ne!(stirred.position, inside);
        let mut still = body(inside, 0.5);
        still.gas.stir = 0.0;
        let before = still.velocity;
        stir(&mut still, &mover, &frame);
        assert_eq!(still.position, inside);
        assert_eq!(still.velocity, before);
    }
}
