//! Continuous collision: fast bodies are swept against static shapes and
//! retreat to their earliest time of impact; bullets also sweep against the
//! other dynamic bodies, after the fast bodies have retreated.

use crate::collision;
use crate::collision::shape_cast;
use crate::collision::voxel_cast;
use crate::collision::voxel_narrow::{self, Collider};
use crate::parallel::blocks;
use crate::shape::Cuboid;
use crate::world;
use std::ops::Range;

use voxel_math::Vec3;

use crate::body::WorldAccess;
use crate::collision::{BoxPose, box_aabb, world_pose};
use crate::contact::AWAKE_SET;
use crate::voxels::VoxelCollision;

/// Fraction of its smallest extent a body must travel in a step to be swept.
const FAST_TRAVEL_FRACTION: f32 = 0.5;

/// Active bodies per block in the first sweep. A sweep of a voxel shape
/// costs far more than the test that finds a body slow, so blocks are small
/// enough to spread the few bodies that are swept over the threads.
const SWEEP_GRAIN: usize = 8;

/// Bullets per block in the bullet sweep.
const BULLET_GRAIN: usize = 8;

/// What the first sweep found in a block of active bodies.
#[derive(Debug, Default)]
struct SweepBlock {
    /// Indices of the bullets that moved fast, in index order.
    bullets: Vec<u32>,
    /// Index and retreat fraction of the fast bodies that hit a static shape.
    retreats: Vec<(u32, f32)>,
}

/// Most poses a voxel shape is tried at along its travel.
const MAX_VOXEL_STEPS: u32 = 32;

/// Halvings of the last step of a voxel sweep that find where the shape first
/// touches, so that it stops against the surface and not up to half a cell
/// short of it, out of reach of any contact.
const REFINE_ITERATIONS: u32 = 8;

/// Fraction of a cell a moving voxel shape may sink into a target before the
/// pose counts as hit.
const PENETRATION_FRACTION: f32 = 0.25;

/// Returns the fraction at which a voxel shape moving along `travel` first
/// sinks into a target, found by trying it at steps of half a cell; the pose
/// before the first one that sinks in is where it stops. A shape that already
/// sinks in at its start is not stopped.
fn step_voxels(
    voxels: &VoxelCollision,
    end: &BoxPose,
    travel: Vec3,
    target: &Collider<'_>,
    tolerances: &collision::Tolerances,
    earliest: f32,
) -> f32 {
    let size = voxels.size();
    let sink = -PENETRATION_FRACTION * size;
    let sinks = |fraction: f32| {
        let mut pose = *end;
        pose.center = end.center - travel * (1.0 - fraction);
        voxel_narrow::sinks_into((&pose, voxels), target, tolerances, sink)
    };
    let touches = |fraction: f32| {
        let mut pose = *end;
        pose.center = end.center - travel * (1.0 - fraction);
        voxel_narrow::sinks_into((&pose, voxels), target, tolerances, -tolerances.linear_slop)
    };
    if sinks(0.0) {
        return earliest;
    }
    let steps = ((travel.length() / (0.5 * size)).ceil() as u32).clamp(1, MAX_VOXEL_STEPS);
    for step in 1..=steps {
        let fraction = step as f32 / steps as f32;
        if fraction >= earliest {
            break;
        }
        if sinks(fraction) {
            let mut low = (step - 1) as f32 / steps as f32;
            let mut high = fraction;
            for _ in 0..REFINE_ITERATIONS {
                let middle = 0.5 * (low + high);
                if touches(middle) {
                    high = middle;
                } else {
                    low = middle;
                }
            }
            return low;
        }
    }
    earliest
}

/// Sweeps one shape, at its end pose and moving along `travel`, against a
/// target shape and returns the earliest fraction of impact below `earliest`,
/// or `earliest` when nothing is hit first.
fn sweep_against(
    moving: (&Cuboid, &BoxPose),
    travel: Vec3,
    target: (&Cuboid, &BoxPose),
    tolerances: &collision::Tolerances,
    earliest: f32,
) -> f32 {
    let (shape, end) = moving;
    let (other, other_pose) = target;
    let start = start_pose(end, travel);
    if let Some(voxels) = &shape.voxels {
        let collider = match &other.voxels {
            Some(second) => Collider::Voxels(other_pose, second),
            None => Collider::Box(other_pose, &other.material),
        };
        return step_voxels(voxels, end, travel, &collider, tolerances, earliest);
    }
    let cast = match &other.voxels {
        Some(voxels) => {
            voxel_cast::cast_voxels(&start, travel, other_pose, voxels, tolerances, earliest)
        }
        None => shape_cast::against_box(&start, travel, other_pose, tolerances, earliest),
    };
    if cast.hit && !cast.initial_overlap && cast.fraction < earliest {
        return cast.fraction;
    }
    earliest
}

/// Returns the pose of a box at the start of its travel, given its end pose.
fn start_pose(end: &BoxPose, travel: Vec3) -> BoxPose {
    let mut start = *end;
    start.center = end.center - travel;
    start
}

impl world::World {
    /// Moves an active body back along its travel to a fraction of it and
    /// scales its recorded travel to match.
    fn retreat(&mut self, index: usize, earliest: f32) {
        let slot = self.active_slots[index] as usize;
        let body = self.rigid_bodies.at_mut(self.bodies[slot].handle);
        let delta = &mut self.deltas[index];
        let correction = delta.position * (earliest - 1.0);
        let center = body.world_center_of_mass() + correction;
        let rotation = body.rotation();
        WorldAccess::set_pose(body, center, rotation);
        delta.position *= earliest;
    }

    /// Tells whether an active body travelled far enough to be swept.
    fn travelled_fast(&self, index: usize) -> bool {
        let body = self.active_body(index);
        self.deltas[index].position.length() > FAST_TRAVEL_FRACTION * WorldAccess::min_extent(body)
    }

    /// Sweeps the boxes of an active body along its travel against the
    /// static shapes and returns the earliest fraction of impact below
    /// `earliest`, or `earliest` when nothing is hit first.
    fn earliest_static_hit(
        &self,
        index: usize,
        earliest: f32,
        tolerances: &collision::Tolerances,
    ) -> f32 {
        let body = self.active_body(index);
        let travel = self.deltas[index].position;
        let shapes = self.shapes();
        let margin = self.speculative_distance();
        let mut earliest = earliest;
        for shape in body.boxes() {
            let end = world_pose(body.transform(), shape);
            let start = start_pose(&end, travel);
            let bounds = box_aabb(&start).merge(&box_aabb(&end)).grow(margin);
            self.broad_phase.query_static(&bounds, |reference| {
                earliest = sweep_against(
                    (shape, &end),
                    travel,
                    (shapes.shape_of(*reference), &shapes.pose_of(*reference)),
                    tolerances,
                    earliest,
                );
                true
            });
        }
        earliest
    }

    /// Sweeps a bullet against the static shapes and the other dynamic
    /// bodies, each moved back by its own travel, and returns the earliest
    /// fraction of impact.
    fn earliest_bullet_hit(&self, index: usize, tolerances: &collision::Tolerances) -> f32 {
        let body = self.active_body(index);
        let own = self.bodies[self.active_slots[index] as usize].handle;
        let travel = self.travel_snapshot[index];
        let shapes = self.shapes();
        let margin = self.speculative_distance();
        let mut earliest = self.earliest_static_hit(index, 1.0, tolerances);
        for shape in body.boxes() {
            let end = world_pose(body.transform(), shape);
            let start = start_pose(&end, travel);
            let bounds = box_aabb(&start).merge(&box_aabb(&end)).grow(margin);
            self.broad_phase.query_dynamic(&bounds, |reference| {
                if reference.rigid == own
                    || (body.debris() && self.rigid_bodies.at(reference.rigid).debris())
                {
                    return true;
                }
                let other_slot = reference.rigid.index as usize;
                let other_travel = if self.bodies[other_slot].set == AWAKE_SET {
                    self.travel_snapshot[self.body_local[other_slot] as usize]
                } else {
                    Vec3::ZERO
                };
                let mut target = shapes.pose_of(*reference);
                target.center -= other_travel;
                earliest = sweep_against(
                    (shape, &end),
                    travel - other_travel,
                    (shapes.shape_of(*reference), &target),
                    tolerances,
                    earliest,
                );
                true
            });
        }
        earliest
    }

    /// Sweeps the active bodies of a block: collects the bullets that moved
    /// fast and, for the other fast bodies, the fraction they must retreat to.
    fn sweep_block(&self, range: Range<usize>, tolerances: &collision::Tolerances) -> SweepBlock {
        let mut block = SweepBlock::default();
        for index in range {
            if !self.travelled_fast(index) {
                continue;
            }
            if self.active_body(index).bullet() {
                block.bullets.push(index as u32);
                continue;
            }
            let earliest = self.earliest_static_hit(index, 1.0, tolerances);
            if earliest < 1.0 {
                block.retreats.push((index as u32, earliest));
            }
        }
        block
    }

    /// Retreats fast bodies, and bullets against dynamic bodies, to their
    /// earliest time of impact. Blocks of active bodies are swept
    /// independently, on the pool when there are at least two blocks of them.
    /// A sweep reads only its own body and the static shapes, so the retreats
    /// of the fast non-bullet bodies are applied afterwards in index order;
    /// the bullets found in each block are collected and swept after all of
    /// them, from the travel snapshot taken then.
    pub(crate) fn apply_continuous(&mut self) {
        let tolerances = self.tolerances();
        let count = self.active_slots.len();
        let sweeps = blocks::map(self.task_pool.as_ref(), count, SWEEP_GRAIN, |range| {
            self.sweep_block(range, &tolerances)
        });
        self.bullet_indices.clear();
        for sweep in sweeps {
            self.bullet_indices.extend(sweep.bullets);
            for (index, earliest) in sweep.retreats {
                self.retreat(index as usize, earliest);
            }
        }
        if self.bullet_indices.is_empty() {
            return;
        }
        self.travel_snapshot.clear();
        self.travel_snapshot
            .extend(self.deltas.iter().map(|delta| delta.position));
        let bullets = &self.bullet_indices;
        let hit_blocks = blocks::map(
            self.task_pool.as_ref(),
            bullets.len(),
            BULLET_GRAIN,
            |range| {
                bullets[range]
                    .iter()
                    .map(|&index| self.earliest_bullet_hit(index as usize, &tolerances))
                    .collect::<Vec<f32>>()
            },
        );
        let hits: Vec<f32> = hit_blocks.into_iter().flatten().collect();
        for (k, &hit) in hits.iter().enumerate() {
            if hit < 1.0 {
                self.retreat(self.bullet_indices[k] as usize, hit);
            }
        }
    }
}
