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

use voxel_math::{Quat, Vec3};

use crate::body::WorldAccess;
use crate::collision::{BoxPose, box_aabb};
use crate::contact::AWAKE_SET;
use crate::voxels::VoxelCollision;
use voxel_math::Aabb;

/// Fraction of its smallest extent a body must travel in a step to be swept.
const FAST_TRAVEL_FRACTION: f32 = 0.5;

/// Active bodies per block in the first sweep. A sweep of a voxel shape
/// costs far more than the test that finds a body slow, so blocks are small
/// enough to spread the few bodies that are swept over the threads.
const SWEEP_GRAIN: usize = 2;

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

/// Earliest fraction handed to a sweep that must try the end of the travel
/// too: any fraction above one, so that the last pose is tried and a sweep
/// that hits nothing returns more than one.
const NOT_REACHED: f32 = 2.0;

/// Halvings of the last step of a voxel sweep that find where the shape first
/// touches, so that it stops against the surface and not up to half a cell
/// short of it, out of reach of any contact.
const REFINE_ITERATIONS: u32 = 8;

/// Fraction of a cell a moving voxel shape may sink into a target before the
/// pose counts as hit.
const PENETRATION_FRACTION: f32 = 0.25;

/// Depths, the first included, a shape that may already sink into a target
/// at the start of its sweep is tried at, to find how deep it starts.
const SINK_LEVELS: u32 = 4;

/// Cells between two of the depths a sweep that starts sunk is tried at.
const SINK_LEVEL_STEP: f32 = 0.5;

/// How a body moved during the step, to pose its shapes anywhere along it.
#[derive(Clone, Copy, Debug)]
struct Motion {
    /// Centre of mass at the end of the step, in world space.
    center: Vec3,
    /// Rotation at the end of the step.
    rotation: Quat,
    /// Movement of the centre of mass over the step.
    travel: Vec3,
    /// Turn over the step, applied in world space before the rotation at its
    /// start.
    turn: Quat,
    /// Centre of mass in body space.
    local_center: Vec3,
}

impl Motion {
    /// Returns the pose of a shape of the body at a fraction of the step:
    /// the centre of mass moved along its travel and the rotation turned
    /// along the shorter arc of the turn.
    fn pose_at(&self, shape: &Cuboid, fraction: f32) -> BoxPose {
        let rotation =
            Quat::IDENTITY.slerp(self.turn, fraction) * self.turn.conjugate() * self.rotation;
        let basis = rotation.to_basis();
        BoxPose {
            half_extents: shape.half_extents,
            center: self.center - self.travel * (1.0 - fraction)
                + basis * (shape.transform.origin - self.local_center),
            basis: basis * shape.transform.basis,
        }
    }

    /// Returns the angle of the turn in radians.
    fn angle(&self) -> f32 {
        2.0 * self.turn.w.abs().min(1.0).acos()
    }

    /// Returns the farthest a point within `radius` of the centre of mass
    /// moves over the step.
    fn reach(&self, radius: f32) -> f32 {
        self.travel.length() + self.angle() * radius
    }
}

/// Returns the fraction of the step at which a voxel shape, posed along it
/// by `pose_at`, first sinks into a target, found by trying it at steps that
/// move no point of it more than half a cell of the finer of the two grids;
/// `reach` is the farthest any point moves. The pose before the first one
/// that sinks in is where it stops. A shape that already sinks in at its
/// start, as one that struck and turned can, is stopped where it sinks in
/// deeper by the same margin, so that it cannot go on through. A caller
/// that knows the shape starts clear of the target passes `start_clear` and
/// spares the test of the start.
fn step_voxels(
    voxels: &VoxelCollision,
    (pose_at, reach): (&dyn Fn(f32) -> BoxPose, f32),
    (target, start_clear): (&Collider<'_>, bool),
    tolerances: &collision::Tolerances,
    earliest: f32,
) -> f32 {
    let size = match target {
        Collider::Voxels(_, other) => voxels.size().min(other.size()),
        Collider::Box(_, _) => voxels.size(),
    };
    let sinks_by = |fraction: f32, depth: f32| {
        voxel_narrow::sinks_into((&pose_at(fraction), voxels), target, tolerances, -depth)
    };
    let first = PENETRATION_FRACTION * size;
    let found = if start_clear {
        Some(first)
    } else {
        (0..SINK_LEVELS)
            .map(|level| first + level as f32 * SINK_LEVEL_STEP * size)
            .find(|&depth| !sinks_by(0.0, depth))
    };
    let Some(level) = found else {
        return earliest;
    };
    let touch = if level > PENETRATION_FRACTION * size {
        level - PENETRATION_FRACTION * size
    } else {
        tolerances.linear_slop
    };
    let sinks = |fraction: f32| sinks_by(fraction, level);
    let touches = |fraction: f32| sinks_by(fraction, touch);
    let steps = ((reach / (0.5 * size)).ceil() as u32).clamp(1, MAX_VOXEL_STEPS);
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

/// Sweeps one shape of a body along the body's motion against a target
/// shape and returns the earliest fraction of impact below `earliest`, or
/// `earliest` when nothing is hit first. A voxel shape turns with the body
/// as it goes; a plain box is cast along the travel alone. A voxel target
/// with no solid cell anywhere along the path is passed without trying a
/// pose.
fn sweep_against(
    (shape, motion): (&Cuboid, &Motion),
    target: (&Cuboid, &BoxPose),
    tolerances: &collision::Tolerances,
    earliest: f32,
) -> f32 {
    let (other, other_pose) = target;
    if let Some(voxels) = &shape.voxels {
        let collider = match &other.voxels {
            Some(second) => Collider::Voxels(other_pose, second),
            None => Collider::Box(other_pose, &other.material),
        };
        let pose_at = |fraction: f32| motion.pose_at(shape, fraction);
        let radius =
            (shape.transform.origin - motion.local_center).length() + shape.half_extents.length();
        let reach = motion.reach(radius);
        if let Some(second) = &other.voxels {
            let swept = box_aabb(&pose_at(0.0))
                .merge(&box_aabb(&pose_at(1.0)))
                .grow(motion.angle() * radius + tolerances.linear_slop);
            if !voxel_narrow::solid_within(second, other_pose, &swept) {
                return earliest;
            }
        }
        return step_voxels(
            voxels,
            (&pose_at, reach),
            (&collider, false),
            tolerances,
            earliest,
        );
    }
    let start = start_pose(&motion.pose_at(shape, 1.0), motion.travel);
    let travel = motion.travel;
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

/// Returns the fraction of `travel` at which a shape, starting at `start`,
/// first comes within the linear slop of a target shape: zero when it already
/// is, and nothing when it does not reach the target within its travel.
pub(crate) fn time_of_contact(
    moving: (&Cuboid, &BoxPose),
    travel: Vec3,
    target: (&Cuboid, &BoxPose),
    tolerances: &collision::Tolerances,
) -> Option<f32> {
    let (shape, start) = moving;
    let (other, other_pose) = target;
    if let Some(voxels) = &shape.voxels {
        let collider = match &other.voxels {
            Some(second) => Collider::Voxels(other_pose, second),
            None => Collider::Box(other_pose, &other.material),
        };
        if voxel_narrow::sinks_into(
            (start, voxels),
            &collider,
            tolerances,
            -tolerances.linear_slop,
        ) {
            return Some(0.0);
        }
        let pose_at = |fraction: f32| {
            let mut pose = *start;
            pose.center = start.center + travel * fraction;
            pose
        };
        let fraction = step_voxels(
            voxels,
            (&pose_at, travel.length()),
            (&collider, true),
            tolerances,
            NOT_REACHED,
        );
        return (fraction <= 1.0).then_some(fraction);
    }
    let cast = match &other.voxels {
        Some(voxels) => voxel_cast::cast_voxels(start, travel, other_pose, voxels, tolerances, 1.0),
        None => shape_cast::against_box(start, travel, other_pose, tolerances, 1.0),
    };
    match (cast.hit, cast.initial_overlap) {
        (_, true) => Some(0.0),
        (true, false) => Some(cast.fraction),
        (false, false) => None,
    }
}

/// Returns the pose of a box at the start of its travel, given its end pose.
fn start_pose(end: &BoxPose, travel: Vec3) -> BoxPose {
    let mut start = *end;
    start.center = end.center - travel;
    start
}

impl world::World {
    /// Returns how an active body moved during the step, with its travel
    /// replaced by `travel`.
    fn motion(&self, index: usize, travel: Vec3) -> Motion {
        let body = self.active_body(index);
        Motion {
            center: body.world_center_of_mass(),
            rotation: body.rotation(),
            travel,
            turn: self.deltas[index].rotation,
            local_center: body.center_of_mass(),
        }
    }

    /// Moves an active body back along its travel and its turn to a fraction
    /// of them and scales its recorded travel and turn to match.
    fn retreat(&mut self, index: usize, earliest: f32) {
        let motion = self.motion(index, self.deltas[index].position);
        let turn = Quat::IDENTITY.slerp(motion.turn, earliest);
        let rotation = turn * motion.turn.conjugate() * motion.rotation;
        let center = motion.center - motion.travel * (1.0 - earliest);
        let slot = self.active_slots[index] as usize;
        let body = self.rigid_bodies.at_mut(self.bodies[slot].handle);
        WorldAccess::set_pose(body, center, rotation);
        let delta = &mut self.deltas[index];
        delta.position *= earliest;
        delta.rotation = turn;
    }

    /// Tells whether any point of an active body moved far enough in the
    /// step, by its travel and its turn, to be swept.
    fn travelled_fast(&self, index: usize) -> bool {
        let body = self.active_body(index);
        let motion = self.motion(index, self.deltas[index].position);
        motion.reach(WorldAccess::max_extent(body).length())
            > FAST_TRAVEL_FRACTION * WorldAccess::min_extent(body)
    }

    /// Returns the box that holds a shape of a body at the start and the end
    /// of its motion and everywhere its turn takes it between.
    fn swept_bounds(&self, shape: &Cuboid, motion: &Motion) -> Aabb {
        let radius =
            (shape.transform.origin - motion.local_center).length() + shape.half_extents.length();
        box_aabb(&motion.pose_at(shape, 0.0))
            .merge(&box_aabb(&motion.pose_at(shape, 1.0)))
            .grow(self.speculative_distance() + motion.angle() * radius)
    }

    /// Sweeps the boxes of an active body along its travel and turn against
    /// the static shapes and returns the earliest fraction of impact below
    /// `earliest`, or `earliest` when nothing is hit first.
    fn earliest_static_hit(
        &self,
        index: usize,
        earliest: f32,
        tolerances: &collision::Tolerances,
    ) -> f32 {
        let body = self.active_body(index);
        let motion = self.motion(index, self.deltas[index].position);
        let shapes = self.shapes();
        let mut earliest = earliest;
        for shape in body.boxes() {
            let bounds = self.swept_bounds(shape, &motion);
            self.broad_phase.query_static(&bounds, |reference| {
                earliest = sweep_against(
                    (shape, &motion),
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
        let mut earliest = self.earliest_static_hit(index, 1.0, tolerances);
        for shape in body.boxes() {
            let bounds = self.swept_bounds(shape, &self.motion(index, travel));
            self.broad_phase.query_dynamic(&bounds, |reference| {
                if reference.rigid == own
                    || body.debris()
                    || self.rigid_bodies.at(reference.rigid).debris()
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
                    (shape, &self.motion(index, travel - other_travel)),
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
        let sweeps = blocks::map(self.pool(), count, SWEEP_GRAIN, |range| {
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
        let hit_blocks = blocks::map(self.pool(), bullets.len(), BULLET_GRAIN, |range| {
            bullets[range]
                .iter()
                .map(|&index| self.earliest_bullet_hit(index as usize, &tolerances))
                .collect::<Vec<f32>>()
        });
        let hits: Vec<f32> = hit_blocks.into_iter().flatten().collect();
        for (k, &hit) in hits.iter().enumerate() {
            if hit < 1.0 {
                self.retreat(self.bullet_indices[k] as usize, hit);
            }
        }
    }
}
