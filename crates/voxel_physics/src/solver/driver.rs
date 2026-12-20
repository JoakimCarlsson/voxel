//! The soft step contact solver: preparing constraints from contacts, running
//! the substep stages over the constraint graph colours, and writing impulses
//! and body state back.
//!
//! # Call order
//!
//! One solve is exactly the sequence [`Solver::solve`] runs:
//!
//! 1. [`Solver::build_bodies`] copies the active bodies into the state
//!    and property arrays, with one dummy slot after them.
//! 2. [`Solver::prepare_constraints`] lists the contacts colour by
//!    colour, giving each static body a read-only slot after the dummy, and
//!    prepares one scalar constraint per contact.
//! 3. The stage plan of the `solver::stages` module runs. For each of
//!    `substeps` substeps it integrates velocities, warm starts, solves with
//!    bias, integrates positions and solves relaxed; after the last substep it
//!    applies restitution.
//! 4. [`Solver::store_results`] writes impulses and deltas back, and
//!    [`Solver::write_back_body`] writes each active body's velocities
//!    and pose.
//!
//! Warm start, biased solve, relax solve and restitution each visit the
//! overflow constraints first, as one block, and then colours zero to
//! [`graph::OVERFLOW_COLOR`] exclusive in ascending order; within a colour, in
//! blocks of a few bundles. The contacts of one colour share no writable
//! body, so their order and the thread that solves them do not change the
//! result, and a wide bundle that solves a whole run of them at once gives
//! each contact the bits the scalar kernel gives it alone. Barriers between
//! stages are what keeps the result independent of the thread count.
//!
//! # Lanes
//!
//! When a solve starts, the `simd_lanes` preference picks the width of the
//! bundles of the colours, as the `solver::lanes` module describes: eight
//! lanes with AVX2 when the CPU has it, else four. The overflow constraints
//! always use the scalar kernels. The bundles are packed after the constraints
//! are prepared, in `solver::bundles`.
//!
//! # Threads
//!
//! With a pool and at least 512 contacts, constraint preparation, the stage
//! plan and the write-back of the results run over the pool. The stage plan is
//! one job: the calling thread steps through the stages while the other
//! threads claim blocks of the current stage. Below that size everything runs
//! on the calling thread. Large solves made entirely of small independent
//! islands batch them into SIMD jobs, each running full substeps without
//! global stage barriers. Larger connected islands use the stage plan above.
#![allow(
    unsafe_code,
    clippy::undocumented_unsafe_blocks,
    reason = "raw pointers into the shared body and contact arrays that the stage decomposition keeps disjoint"
)]

use crate::contact::graph;
use crate::parallel::blocks;
use crate::parallel::shared;
use std::sync::Arc;
use std::time::Instant;
use voxel_tasks::{Hook, Pool};

use crate::profile;

use voxel_math::{Quat, Vec3};

use crate::body::{Rigid, WorldAccess};
use crate::contact::{Contact, Softness};
use crate::lane::Lane;

use crate::solver::islands::IslandPlan;

use crate::solver::{
    BodyInput, BodyProps, BodyState, BodyStates, Bundle4, Bundle8, BundleLayout, ConstraintArrays,
    ConstraintEntry, ContactConstraint, LaneWidth, NULL_INDEX, ScalarConstraint, Stage,
    StageBlocks, StageLayout, StageProgress, body_state_from_input, bundle_starts, pack_bundles,
    plan_stages, prepare_constraint, reset_progress, run_stages_parallel, run_stages_serial,
    store_constraint,
};

/// Constraints below which a solve stays on the calling thread.
const PARALLEL_THRESHOLD: usize = 512;

/// Contacts per block when preparing constraints.
const PREPARE_GRAIN: usize = 128;

/// Contacts per block when listing the constraint entries.
const ENTRY_GRAIN: usize = 512;

/// Bodies per block when building the solver bodies.
const BUILD_BODY_GRAIN: usize = 256;

/// Bundles per block when storing constraints.
const STORE_BUNDLE_GRAIN: usize = 64;

/// Bodies per block when storing body results.
const STORE_BODY_GRAIN: usize = 128;

/// Position and rotation change of a body over one solve.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BodyDelta {
    /// Position accumulated over the substeps.
    pub position: Vec3,
    /// Rotation accumulated over the substeps.
    pub rotation: Quat,
}

/// Step timing, gravity and softness parameters shared by all constraints in a
/// solve.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Context {
    /// Step length.
    pub dt: f32,
    /// Reciprocal of the step length.
    pub inv_dt: f32,
    /// Substep length.
    pub h: f32,
    /// Reciprocal of the substep length.
    pub inv_h: f32,
    /// Substeps per step.
    pub substeps: u32,
    /// Acceleration of gravity.
    pub gravity: Vec3,
    /// Softness of contacts between two dynamic bodies.
    pub contact_softness: Softness,
    /// Softness of contacts with a static or kinematic body.
    pub static_softness: Softness,
    /// Largest speed at which penetration is resolved.
    pub push_out_speed: f32,
    /// Approach speed below which restitution is ignored.
    pub restitution_threshold: f32,
    /// Allowed penetration.
    pub linear_slop: f32,
}

/// Velocity and rotation centre of a static body that moves, such as a
/// kinematic platform.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct KinematicMotion {
    /// Linear velocity.
    pub velocity: Vec3,
    /// Angular velocity.
    pub angular_velocity: Vec3,
    /// World position about which it rotates.
    pub center: Vec3,
}

/// Everything one call to [`Solver::solve`] reads and writes.
pub struct Inputs<'a> {
    /// All contacts, indexed by contact id; the touching ones named by the
    /// colours are read and have their impulses and relative velocities
    /// written.
    pub contacts: &'a mut [Contact],
    /// The contacts of each graph colour, [`graph::COLOR_COUNT`] lists with the
    /// overflow colour last.
    pub colors: &'a [&'a [u32]],
    /// Index into `bodies` of each rigid body slot.
    pub body_local: &'a [u32],
    /// The active bodies, in solver order.
    pub bodies: &'a [BodyInput],
    /// Motion of each static body, indexed by static body slot.
    pub static_motions: &'a [KinematicMotion],
    /// The joints to solve, in the order they are solved in; their body
    /// slots are filled in and their impulses written.
    pub joints: &'a mut [crate::joint::Sim],
    /// Receives the pose change of each active body.
    pub deltas: &'a mut [BodyDelta],
    /// Step parameters.
    pub context: Context,
    /// Worker pool, or none to solve on the calling thread.
    pub pool: Option<&'a Pool>,
    /// The most touching contacts a group of bodies joined by contacts can
    /// hold, when the caller knows a bound, and zero otherwise. A solve with
    /// a group too large to batch is not searched for small groups.
    pub largest_island: usize,
}

/// Wall-clock time of each phase of the last solve, in milliseconds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Timings {
    /// Building bodies and preparing constraints.
    pub prepare_ms: f64,
    /// Running the substeps and restitution.
    pub iterate_ms: f64,
    /// Writing results back.
    pub store_ms: f64,
}

/// Soft step contact solver. The colours run on bundles of four or eight
/// contacts, the overflow constraints on the scalar kernels.
#[derive(Debug, Default)]
pub struct Solver {
    /// State of each active body, then the dummy slot, then read-only static
    /// slots.
    states: Vec<BodyState>,
    /// Integration inputs parallel to `states`.
    props: Vec<BodyProps>,
    /// Read-only slot of each static body, or [`NULL_INDEX`] until used.
    static_lookup: Vec<u32>,
    /// Number of active bodies; the slots below are written, the others not.
    writable_count: u32,
    /// Slot of the dummy body that stands in for an unknown static body.
    dummy_index: u32,
    /// The contacts to solve, colour by colour.
    entries: Vec<ConstraintEntry>,
    /// The constraint of each entry.
    scalars: Vec<ScalarConstraint>,
    /// First entry of each colour, and the entry count at the end.
    color_start: [u32; graph::COLOR_COUNT as usize + 1],
    /// Solver width requested by the caller.
    lane_preference: u32,
    /// Width chosen when the last solve started.
    width: LaneWidth,
    /// Bundles of four contacts of the last solve, when that was the width.
    wide4: Vec<Bundle4>,
    /// Bundles of eight contacts of the last solve, when that was the width.
    wide8: Vec<Bundle8>,
    /// First bundle of each colour, and the bundle count at the end; the first
    /// constraint of each colour with the scalar width.
    item_start: [usize; graph::OVERFLOW_COLOR as usize + 1],
    /// Stage plan of the last solve.
    stages: Vec<Stage>,
    /// Block counters of each stage.
    progress: Vec<StageProgress>,
    /// Timings of the last solve.
    timings: Timings,
    /// Reusable work lists of independent small islands.
    island_plan: IslandPlan,
    /// Whether the current solve uses independent island jobs.
    independent_islands: bool,
    /// How many joints the current solve holds.
    joint_count: usize,
    /// Receiver of the solver zones, if any.
    hook: Option<Arc<dyn Hook>>,
}

impl Solver {
    /// Creates a solver with empty arrays.
    pub fn new() -> Self {
        Self::default()
    }

    /// Solves all contacts for one step and writes impulses and deltas back to
    /// the contacts and `deltas`. The bodies themselves are written with
    /// [`write_back_body`](Self::write_back_body) afterwards.
    pub fn solve(&mut self, inputs: &mut Inputs) {
        let context = inputs.context;
        self.width = LaneWidth::select(self.lane_preference);
        let mut mark = Instant::now();
        self.zone_begin(profile::ZONE_PREPARE_CONTACTS);
        self.build_bodies(inputs.bodies, &context, inputs.pool);
        self.prepare_constraints(inputs);
        self.plan_stages(&context);
        self.zone_end();
        self.timings.prepare_ms = elapsed_ms(mark);
        mark = Instant::now();
        self.zone_begin(profile::ZONE_SOLVE_CONTACTS);
        self.run_stages(inputs.pool, &context, inputs.joints);
        self.zone_end();
        self.timings.iterate_ms = elapsed_ms(mark);
        mark = Instant::now();
        self.store_results(inputs);
        self.timings.store_ms = elapsed_ms(mark);
    }

    /// Installs or removes the receiver of the solver zones.
    pub fn set_hook(&mut self, hook: Option<Arc<dyn Hook>>) {
        self.hook = hook;
    }

    /// Opens a zone on the hook, if there is one.
    fn zone_begin(&self, zone: u32) {
        if let Some(hook) = &self.hook {
            hook.zone_begin(zone);
        }
    }

    /// Closes the innermost zone on the hook, if there is one.
    fn zone_end(&self) {
        if let Some(hook) = &self.hook {
            hook.zone_end();
        }
    }

    /// Reports the phase timings of the last solve.
    pub fn timings(&self) -> &Timings {
        &self.timings
    }

    /// Sets the preferred SIMD width, which the next solve honours. Zero or
    /// at least eight prefers eight lanes when the CPU has AVX2, and any other
    /// value selects four. One is not in the solver: it selects the scalar
    /// kernels for every colour, which gives the same bits and exists to check
    /// that.
    pub fn set_lane_preference(&mut self, lanes: u32) {
        self.lane_preference = lanes;
    }

    /// Reports the SIMD width of the last solve: one, four or eight.
    pub fn lanes(&self) -> u32 {
        self.width.lanes() as u32
    }

    /// Copies the active bodies into the state and property arrays, followed
    /// by one zeroed dummy slot, and forgets the static slots of the previous
    /// step. The bodies are copied in blocks, on the pool when one is given
    /// and there are at least two blocks of them.
    ///
    /// Sound because each block writes its own range of both arrays.
    pub fn build_bodies(&mut self, bodies: &[BodyInput], context: &Context, pool: Option<&Pool>) {
        let count = bodies.len() as u32;
        self.writable_count = count;
        self.dummy_index = count;
        self.states.resize(bodies.len(), BodyState::default());
        self.props.resize(bodies.len(), BodyProps::default());
        let states = shared::Slice::new(&mut self.states);
        let props = shared::Slice::new(&mut self.props);
        blocks::run_split(pool, bodies.len(), BUILD_BODY_GRAIN, |range| {
            let block_states = unsafe { states.range_mut(range.clone()) };
            let block_props = unsafe { props.range_mut(range.clone()) };
            for ((state, props), input) in
                block_states.iter_mut().zip(block_props).zip(&bodies[range])
            {
                *state = body_state_from_input(input);
                *props = BodyProps::from_input(input, context.gravity, context.h);
            }
        });
        self.states.push(BodyState::default());
        self.props.push(BodyProps::default());
    }

    /// Returns the slot of a static body, creating a read-only entry on first
    /// use, or the dummy slot when the index is out of range.
    fn read_only_static(&mut self, motions: &[KinematicMotion], fixed_index: u32) -> u32 {
        if fixed_index as usize >= motions.len() {
            return self.dummy_index;
        }
        let entry = self.static_lookup[fixed_index as usize];
        if entry != NULL_INDEX {
            return entry;
        }
        let motion = &motions[fixed_index as usize];
        let state = BodyState {
            velocity: motion.velocity,
            angular_velocity: motion.angular_velocity,
            ..BodyState::default()
        };
        let props = BodyProps {
            center: motion.center,
            ..BodyProps::default()
        };
        let slot = self.states.len() as u32;
        self.static_lookup[fixed_index as usize] = slot;
        self.states.push(state);
        self.props.push(props);
        slot
    }

    /// Lists the contacts colour by colour with their body slots and records
    /// where each colour starts. The contacts are read in blocks, on the pool
    /// when one is given and there are at least two blocks of them; static
    /// bodies then receive read-only slots in the order their contacts are
    /// listed.
    ///
    /// Sound because each block writes its own range of the entries.
    pub fn collect_entries(
        &mut self,
        contacts: &[Contact],
        colors: &[&[u32]],
        body_local: &[u32],
        static_motions: &[KinematicMotion],
        pool: Option<&Pool>,
    ) {
        let kept = self.dummy_index as usize + 1;
        self.states.truncate(kept);
        self.props.truncate(kept);
        self.static_lookup.clear();
        self.static_lookup.resize(static_motions.len(), NULL_INDEX);
        let mut total = 0;
        for (color, list) in colors.iter().enumerate().take(graph::COLOR_COUNT as usize) {
            self.color_start[color] = total as u32;
            total += list.len();
        }
        self.color_start[graph::COLOR_COUNT as usize] = total as u32;
        self.entries.resize(total, ConstraintEntry::default());
        let entries = shared::Slice::new(&mut self.entries);
        let color_start = &self.color_start;
        blocks::run_split(pool, total, ENTRY_GRAIN, |range| {
            let block = unsafe { entries.range_mut(range.clone()) };
            let mut color = color_start[1..=graph::COLOR_COUNT as usize]
                .partition_point(|&end| end as usize <= range.start);
            for (offset, entry) in block.iter_mut().enumerate() {
                let position = range.start + offset;
                while position >= color_start[color + 1] as usize {
                    color += 1;
                }
                let index = colors[color][position - color_start[color] as usize];
                let contact = &contacts[index as usize];
                let b_fixed = contact.shape_b.is_static();
                *entry = ConstraintEntry {
                    contact: index,
                    body_a: body_local[contact.shape_a.rigid.index as usize],
                    body_b: if b_fixed {
                        contact.shape_b.fixed.index
                    } else {
                        body_local[contact.shape_b.rigid.index as usize]
                    },
                    b_fixed,
                };
            }
        });
        for position in 0..total {
            if self.entries[position].b_fixed {
                let fixed = self.entries[position].body_b;
                self.entries[position].body_b = self.read_only_static(static_motions, fixed);
            }
        }
    }

    /// Returns the range of constraints of a colour, in entry order.
    fn color_range(&self, color: u32) -> std::ops::Range<usize> {
        self.color_start[color as usize] as usize..self.color_start[color as usize + 1] as usize
    }

    /// Returns the pool when this solve is large enough to use it.
    fn pool_for_size<'p>(&self, pool: Option<&'p Pool>) -> Option<&'p Pool> {
        pool.filter(|pool| pool.thread_count() > 1 && self.entries.len() >= PARALLEL_THRESHOLD)
    }

    /// Lists the contacts and prepares one scalar constraint for each, in
    /// entry order, in blocks over the pool for a large solve.
    ///
    /// The blocks write disjoint constraints, and the constraints belong to
    /// distinct contacts, so no two blocks touch the same contact; the body
    /// arrays are only read.
    pub fn prepare_constraints(&mut self, inputs: &mut Inputs) {
        self.collect_entries(
            inputs.contacts,
            inputs.colors,
            inputs.body_local,
            inputs.static_motions,
            inputs.pool,
        );
        for position in 0..inputs.joints.len() {
            let joint = inputs.joints[position];
            let body_b = if joint.b_static {
                self.read_only_static(inputs.static_motions, joint.source_b)
            } else {
                joint.source_b
            };
            inputs.joints[position].body_a = joint.active_a;
            inputs.joints[position].body_b = body_b;
        }
        self.joint_count = inputs.joints.len();
        self.scalars
            .resize(self.entries.len(), ScalarConstraint::default());
        let pool = self.pool_for_size(inputs.pool);
        let contacts = shared::Slice::new(&mut *inputs.contacts);
        let scalars = shared::Slice::new(&mut self.scalars);
        let (entries, states, props) = (&self.entries, &self.states, &self.props);
        let context = &inputs.context;
        blocks::run(pool, entries.len(), PREPARE_GRAIN, |range| {
            let prepared = unsafe { scalars.range_mut(range.clone()) };
            for (slot, entry) in prepared.iter_mut().zip(&entries[range]) {
                let contact = unsafe { contacts.get_mut(entry.contact as usize) };
                *slot = prepare_constraint(entry, contact, states, props, context);
            }
        });
        self.independent_islands = inputs.joints.is_empty()
            && pool.is_some()
            && self.width != LaneWidth::Scalar
            && IslandPlan::may_fit(inputs.largest_island)
            && self.island_plan.build(
                self.writable_count as usize,
                &self.entries,
                &self.color_start,
            );
        if self.independent_islands {
            self.island_plan
                .pack(pool, &self.scalars, self.width, self.dummy_index);
        } else {
            self.bundle_colors(pool);
        }
    }

    /// Packs the colours below the overflow colour into bundles of the chosen
    /// width, or leaves them as the scalar constraints for the scalar width,
    /// and records where each colour starts in the items the stages run over.
    fn bundle_colors(&mut self, pool: Option<&Pool>) {
        let color_start: [usize; graph::OVERFLOW_COLOR as usize + 1] =
            std::array::from_fn(|color| self.color_start[color] as usize);
        let lanes = self.width.lanes();
        self.item_start = match self.width {
            LaneWidth::Scalar => color_start,
            _ => bundle_starts(&color_start, lanes),
        };
        let layout = BundleLayout {
            color_start: &color_start,
            bundle_start: &self.item_start,
            dummy_body: self.dummy_index,
        };
        match self.width {
            LaneWidth::Scalar => {}
            LaneWidth::Wide4 => pack_bundles(&mut self.wide4, &self.scalars, &layout, pool),
            LaneWidth::Wide8 => pack_bundles(&mut self.wide8, &self.scalars, &layout, pool),
        }
    }

    /// Builds the stage plan of the solve and resets its progress counters.
    fn plan_stages(&mut self, context: &Context) {
        if self.independent_islands {
            return;
        }
        let layout = StageLayout {
            substeps: context.substeps,
            bodies: self.writable_count as usize,
            overflow: self.color_range(graph::OVERFLOW_COLOR),
            joints: self.joint_count,
            item_start: &self.item_start,
            width: self.width,
        };
        plan_stages(&mut self.stages, &layout);
        reset_progress(&mut self.progress, self.stages.len());
    }

    /// Runs the stage plan: every substep and then restitution, on the pool
    /// when the solve is large and on the calling thread otherwise.
    fn run_stages(
        &mut self,
        pool: Option<&Pool>,
        context: &Context,
        joints: &mut [crate::joint::Sim],
    ) {
        let pool = self.pool_for_size(pool);
        let states = unsafe { BodyStates::new(&mut self.states, self.writable_count) };
        if self.independent_islands {
            unsafe {
                self.island_plan
                    .run(pool, &states, &mut self.props, &mut self.scalars, context);
            }
            return;
        }
        let constraints = ConstraintArrays {
            scalars: &mut self.scalars,
            wide4: &mut self.wide4,
            wide8: &mut self.wide8,
        };
        let data = StageBlocks::new(states, &mut self.props, constraints, joints, context);
        match pool {
            Some(pool) => run_stages_parallel(pool, &self.stages, &self.progress, &data),
            None => run_stages_serial(&self.stages, &data),
        }
    }

    /// Writes the solved impulses of every constraint back to its contact and
    /// the pose change of every active body to the deltas. The overflow
    /// constraints go first, on the calling thread, and the rest in blocks
    /// over the pool for a large solve.
    pub fn store_results(&self, inputs: &mut Inputs) {
        let pool = self.pool_for_size(inputs.pool);
        let contacts = shared::Slice::new(&mut *inputs.contacts);
        store_constraints(
            &self.scalars[self.color_range(graph::OVERFLOW_COLOR)],
            &contacts,
        );
        if self.independent_islands {
            self.island_plan.store(pool, &self.scalars, &contacts);
        } else {
            let bundles = self.item_start[graph::OVERFLOW_COLOR as usize];
            match self.width {
                LaneWidth::Scalar => store_blocks(pool, &self.scalars[..bundles], &contacts),
                LaneWidth::Wide4 => store_blocks(pool, &self.wide4[..bundles], &contacts),
                LaneWidth::Wide8 => store_blocks(pool, &self.wide8[..bundles], &contacts),
            }
        }
        let writable = self.writable_count as usize;
        let deltas = shared::Slice::new(&mut *inputs.deltas);
        blocks::run(pool, writable, STORE_BODY_GRAIN, |range| {
            let block = unsafe { deltas.range_mut(range.clone()) };
            for (delta, state) in block.iter_mut().zip(&self.states[range]) {
                *delta = BodyDelta {
                    position: state.delta_position,
                    rotation: state.delta_rotation,
                };
            }
        });
    }

    /// Writes the solved velocities and pose of an active body back to it.
    pub fn write_back_body(&self, index: usize, body: &mut Rigid) {
        let state = &self.states[index];
        let props = &self.props[index];
        *WorldAccess::linear_velocity_mut(body) = state.velocity;
        *WorldAccess::angular_velocity_mut(body) = state.angular_velocity;
        WorldAccess::set_pose(body, props.center, props.rotation);
    }
}

/// Writes the impulses of every occupied lane of the constraints back to their
/// contacts.
///
/// The lanes of the constraints belong to distinct contacts, so no contact is
/// written twice.
pub(super) fn store_constraints<F: Lane, const N: usize>(
    constraints: &[ContactConstraint<F, N>],
    contacts: &shared::Slice<Contact>,
) {
    for constraint in constraints {
        for (lane, &index) in constraint.contact.iter().enumerate() {
            if index != NULL_INDEX {
                let contact = unsafe { contacts.get_mut(index as usize) };
                store_constraint(constraint, lane, contact);
            }
        }
    }
}

/// Writes back the constraints in blocks over the pool for a large solve.
fn store_blocks<F: Lane, const N: usize>(
    pool: Option<&Pool>,
    constraints: &[ContactConstraint<F, N>],
    contacts: &shared::Slice<Contact>,
) {
    blocks::run(pool, constraints.len(), STORE_BUNDLE_GRAIN, |range| {
        store_constraints(&constraints[range], contacts);
    });
}

/// Returns the milliseconds elapsed since a mark.
fn elapsed_ms(from: Instant) -> f64 {
    from.elapsed().as_secs_f64() * 1000.0
}
