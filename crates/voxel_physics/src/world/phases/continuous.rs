//! Continuous collision: fast bodies are swept against static shapes and
//! retreat to their earliest time of impact; bullets also sweep against the
//! other dynamic bodies, after the fast bodies have retreated.

use crate::collision;
use crate::collision::ray_cast;
use crate::collision::shape_cast;
use crate::collision::voxel_cast;
use crate::collision::voxel_narrow::{self, Collider};
use crate::parallel::blocks;
use crate::shape::Cuboid;
use crate::world;

use voxel_math::{Quat, Vec3};

use crate::body::WorldAccess;
use crate::collision::{BoxPose, box_aabb};
use crate::contact::AWAKE_SET;
use crate::voxels::VoxelCollision;
use voxel_math::Aabb;

/// Fraction of its smallest extent a body must travel in a step to be swept.
const FAST_TRAVEL_FRACTION: f32 = 0.5;

/// Active bodies per block when the bodies that moved fast are picked out.
const FAST_GRAIN: usize = 256;

/// Fast bodies per block in the first sweep. A sweep of a voxel shape costs
/// so much that blocks are small enough to spread the bodies that are swept
/// evenly over the threads.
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

/// Cells of the finer grid no point of a voxel shape moves more than between
/// two poses it is tried at. A whole cell lets a fast shape through a thin
/// wall between two poses.
const SWEEP_STEP_CELLS: f32 = 0.5;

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
/// move no point of it more than [`SWEEP_STEP_CELLS`] of a cell of the finer
/// of the two grids; `reach` is the farthest any point moves. The pose
/// before the first one
/// that sinks in is where it stops. A shape that already sinks in at its
/// start, as one that struck and turned can, is stopped where it sinks in
/// deeper by the same margin, so that it cannot go on through. A caller
/// that knows the shape starts clear of the target passes `start_clear` and
/// spares the test of the start. Otherwise the poses are tried at the first
/// margin before the start is looked at: a sweep none of whose poses sinks
/// in by it passes no deeper margin either and is done, and one whose start
/// turns out clear has its first sinking pose already.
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
    let steps = ((reach / (SWEEP_STEP_CELLS * size)).ceil() as u32).clamp(1, MAX_VOXEL_STEPS);
    let fraction_of = |step: u32| step as f32 / steps as f32;
    let first_sinking = |depth: f32| {
        (1..=steps)
            .take_while(|&step| fraction_of(step) < earliest)
            .find(|&step| sinks_by(fraction_of(step), depth))
    };
    let known = if start_clear {
        None
    } else {
        let Some(step) = first_sinking(first) else {
            return earliest;
        };
        Some(step)
    };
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
    let touches = |fraction: f32| sinks_by(fraction, touch);
    let reached = match known {
        Some(step) if level == first => Some(step),
        _ => first_sinking(level),
    };
    let Some(step) = reached else {
        return earliest;
    };
    let mut low = fraction_of(step - 1);
    let mut high = fraction_of(step);
    for _ in 0..REFINE_ITERATIONS {
        let middle = 0.5 * (low + high);
        if touches(middle) {
            high = middle;
        } else {
            low = middle;
        }
    }
    low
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
    /// `earliest`, or `earliest` when nothing is hit first. A debris body is
    /// swept as [`Self::earliest_debris_hit`] describes.
    fn earliest_static_hit(
        &self,
        index: usize,
        earliest: f32,
        tolerances: &collision::Tolerances,
    ) -> f32 {
        let body = self.active_body(index);
        if body.debris() {
            return self.earliest_debris_hit(index, earliest);
        }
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

    /// Sweeps a debris body against the static shapes as the point of its
    /// box that leads along its travel, and returns the earliest fraction at
    /// which that point reaches a static shape, below `earliest`, or
    /// `earliest` when it reaches none.
    ///
    /// A crumb is a few cells across, there are thousands of them after a
    /// blast, and all one has to be kept from is going through a wall. So it
    /// is not posed along its path and tried cell by cell as a larger piece
    /// is: a ray is cast from the middle of each of its boxes along the
    /// travel, as far as the travel and the reach of the box along it. Where
    /// the ray enters a shape, the leading face of the box has touched it,
    /// and the crumb stops there; its contacts settle the rest. A crumb
    /// whose leading face is already against a shape goes half the way that
    /// is left to its middle, so that it never goes through and never
    /// hangs.
    fn earliest_debris_hit(&self, index: usize, earliest: f32) -> f32 {
        let body = self.active_body(index);
        let motion = self.motion(index, self.deltas[index].position);
        let length = motion.travel.length();
        if length <= f32::EPSILON {
            return earliest;
        }
        let direction = motion.travel / length;
        let shapes = self.shapes();
        let mut earliest = earliest;
        for shape in body.boxes() {
            let end = motion.pose_at(shape, 1.0);
            let lead = direction.dot(end.basis.x).abs() * end.half_extents.x
                + direction.dot(end.basis.y).abs() * end.half_extents.y
                + direction.dot(end.basis.z).abs() * end.half_extents.z;
            let query = ray_cast::Query {
                origin: end.center - motion.travel,
                translation: direction * (length + lead),
            };
            let bounds = self.swept_bounds(shape, &motion);
            self.broad_phase.query_static(&bounds, |reference| {
                let pose = shapes.pose_of(*reference);
                let hit = match &shapes.shape_of(*reference).voxels {
                    Some(voxels) => voxel_cast::ray_voxels(&query, &pose, voxels, 1.0),
                    None => ray_cast::against_box(&query, &pose, 1.0),
                };
                if hit.hit {
                    let reached = hit.fraction * (length + lead);
                    let allowed = reached - lead;
                    if allowed > 0.0 {
                        earliest = earliest.min(allowed / length);
                    } else if reached <= length {
                        earliest = earliest.min(0.5 * reached / length);
                    }
                }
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

    /// Sweeps the fast active bodies of a block: collects the bullets and,
    /// for the others, the fraction they must retreat to.
    fn sweep_block(&self, fast: &[u32], tolerances: &collision::Tolerances) -> SweepBlock {
        let mut block = SweepBlock::default();
        for &index in fast {
            if self.active_body(index as usize).bullet() {
                block.bullets.push(index);
                continue;
            }
            let earliest = self.earliest_static_hit(index as usize, 1.0, tolerances);
            if earliest < 1.0 {
                block.retreats.push((index, earliest));
            }
        }
        block
    }

    /// About how much the sweep of an active body costs beside the others:
    /// the solid cells of its voxel shapes, or nothing for a debris body,
    /// whose sweep is a ray.
    fn sweep_weight(&self, index: usize) -> u32 {
        let body = self.active_body(index);
        if body.debris() {
            return 0;
        }
        body.boxes()
            .iter()
            .map(|shape| {
                shape
                    .voxels
                    .as_ref()
                    .map_or(1, |voxels| voxels.solid_count().max(1))
            })
            .fold(0, u32::saturating_add)
    }

    /// Retreats fast bodies, and bullets against dynamic bodies, to their
    /// earliest time of impact. The bodies that moved fast are picked out
    /// first, in large blocks, and then swept in small ones, both on the pool
    /// when there are at least two blocks. The sweep of a large voxel body
    /// takes hundreds of times as long as that of a crumb, so the bodies are
    /// swept heaviest first: the threads then each start on a heavy one, and
    /// none is left to finish one alone after the rest are done.
    /// A sweep reads only its own body and the static shapes, so the retreats
    /// of the fast non-bullet bodies are applied afterwards in index order;
    /// the bullets found in each block are collected and swept after all of
    /// them, in index order, from the travel snapshot taken then.
    pub(crate) fn apply_continuous(&mut self) {
        let tolerances = self.tolerances();
        let count = self.active_slots.len();
        let picked = blocks::map(self.pool(), count, FAST_GRAIN, |range| {
            range
                .filter(|&index| self.travelled_fast(index))
                .map(|index| index as u32)
                .collect::<Vec<u32>>()
        });
        let mut fast = std::mem::take(&mut self.fast_indices);
        fast.clear();
        for block in picked {
            fast.extend(block);
        }
        let mut heavy: Vec<(std::cmp::Reverse<u32>, u32)> = Vec::new();
        let mut order: Vec<u32> = Vec::with_capacity(fast.len());
        for &index in &fast {
            match self.sweep_weight(index as usize) {
                0 => order.push(index),
                weight => heavy.push((std::cmp::Reverse(weight), index)),
            }
        }
        heavy.sort_unstable();
        let light = order.split_off(0);
        order.extend(heavy.iter().map(|&(_, index)| index));
        order.extend(light);
        let sweeps = blocks::map(self.pool(), order.len(), SWEEP_GRAIN, |range| {
            self.sweep_block(&order[range], &tolerances)
        });
        self.fast_indices = fast;
        self.bullet_indices.clear();
        let mut retreats: Vec<(u32, f32)> = Vec::new();
        for sweep in sweeps {
            self.bullet_indices.extend(sweep.bullets);
            retreats.extend(sweep.retreats);
        }
        self.bullet_indices.sort_unstable();
        retreats.sort_unstable_by_key(|&(index, _)| index);
        for (index, earliest) in retreats {
            self.retreat(index as usize, earliest);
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
