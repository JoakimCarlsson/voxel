//! The stage plan of a solve and the runner that executes it, on one thread or
//! spread over the task pool.
//!
//! A solve is one long list of stages: for each substep the velocity
//! integration, the warm start, the biased solve, the position integration and
//! the relax solve, and then restitution. A constraint stage covers the
//! overflow constraints as one block and then one stage per colour, cut into
//! blocks of a few contacts; a body stage covers the active bodies. The blocks
//! of one stage are independent, and the stages are separated by barriers.
//!
//! The overflow constraints always run through the scalar kernels. The
//! colours run on bundles of the width the solver chose, and their blocks and
//! grain are counted in bundles, so a block is the same few contacts whatever
//! the width; with the scalar width a bundle is one contact.
//!
//! The pool runs the whole list as a single job. The calling thread steps
//! through the stages, and every other thread claims blocks of the current
//! stage through atomic counters; the caller moves on once all blocks of a
//! stage have finished.
#![allow(
    unsafe_code,
    clippy::undocumented_unsafe_blocks,
    reason = "raw pointers into the shared body and contact arrays that the stage decomposition keeps disjoint"
)]

use crate::contact::graph;
use crate::parallel::shared;
use crate::solver;
use std::ops::Range;
use std::sync::atomic::{AtomicU32, Ordering};
use voxel_tasks::Pool;

use crate::lane::Lane;

use crate::solver::{
    BodyProps, BodyStates, Bundle4, Bundle8, ContactConstraint, LaneWidth, NULL_INDEX,
    ScalarConstraint, integrate_positions, integrate_velocities, restitution_constraint, run_wide8,
    solve_constraint, warm_start_constraint,
};

/// Contacts per block of a colour stage.
const CONTACTS_PER_BLOCK: usize = 16;

/// Bodies per block of a body stage.
const BODIES_PER_BLOCK: usize = 256;

/// The kinds of work a stage performs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StageKind {
    /// Force, torque and damping on the velocities of the active bodies.
    IntegrateVelocities,
    /// Impulses carried over from the previous step.
    WarmStart,
    /// Normal solve with the soft spring bias.
    SolveBiased,
    /// Poses and deltas advanced by the substep.
    IntegratePositions,
    /// Normal solve without bias, then friction.
    SolveRelax,
    /// Bounce of the points that approached fast.
    Restitution,
    /// Impulses of the joints carried over from the previous substep.
    JointWarmStart,
    /// Joints solved with the bias that removes their error.
    JointSolveBiased,
    /// Joints solved without bias.
    JointSolveRelax,
}

/// A run of blocks of one kind over a range of bodies or constraints,
/// executed between barriers.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Stage {
    /// Kind of work.
    kind: StageKind,
    /// Kind of items of a constraint stage: scalar constraints or bundles of
    /// this width. Unused by body stages.
    width: LaneWidth,
    /// First item.
    begin: usize,
    /// One past the last item.
    end: usize,
    /// Items per block.
    grain: usize,
    /// Number of blocks.
    blocks: u32,
}

/// Atomic counters tracking how many blocks of a stage have been claimed and
/// finished, each pair on its own cache line.
#[derive(Debug, Default)]
#[repr(align(64))]
pub(crate) struct StageProgress {
    /// Blocks claimed so far.
    next: AtomicU32,
    /// Blocks finished so far.
    done: AtomicU32,
}

/// What the planner needs to know about a solve.
#[derive(Clone, Debug)]
pub(crate) struct StageLayout<'a> {
    /// Substeps per step.
    pub substeps: u32,
    /// Number of active bodies.
    pub bodies: usize,
    /// The scalar constraints of the overflow colour.
    pub overflow: Range<usize>,
    /// Number of joints.
    pub joints: usize,
    /// First item of each colour below the overflow colour, and the item count
    /// at the end: bundle indices, or constraint indices with the scalar width.
    pub item_start: &'a [usize; graph::OVERFLOW_COLOR as usize + 1],
    /// What the items of the colours are.
    pub width: LaneWidth,
}

/// Appends a stage, ignoring empty ranges.
fn add_stage(
    stages: &mut Vec<Stage>,
    kind: StageKind,
    width: LaneWidth,
    range: Range<usize>,
    grain: usize,
) {
    if range.is_empty() {
        return;
    }
    stages.push(Stage {
        kind,
        width,
        begin: range.start,
        end: range.end,
        grain,
        blocks: range.len().div_ceil(grain) as u32,
    });
}

/// Appends the overflow stage and one stage per colour for a constraint kind.
fn add_constraint_stages(stages: &mut Vec<Stage>, kind: StageKind, layout: &StageLayout) {
    let overflow_grain = layout.overflow.len().max(1);
    add_stage(
        stages,
        kind,
        LaneWidth::Scalar,
        layout.overflow.clone(),
        overflow_grain,
    );
    let grain = (CONTACTS_PER_BLOCK / layout.width.lanes()).max(1);
    for color in 0..graph::OVERFLOW_COLOR as usize {
        let items = layout.item_start[color]..layout.item_start[color + 1];
        add_stage(stages, kind, layout.width, items, grain);
    }
}

/// Appends the stage of the joints for a kind: all of them as one block, so
/// that one thread solves them in order.
fn add_joint_stage(stages: &mut Vec<Stage>, kind: StageKind, layout: &StageLayout) {
    add_stage(
        stages,
        kind,
        LaneWidth::Scalar,
        0..layout.joints,
        layout.joints.max(1),
    );
}

/// Builds the ordered stage list of every substep plus restitution. The
/// joints go before the contacts in each kind of constraint stage.
pub(crate) fn plan_stages(stages: &mut Vec<Stage>, layout: &StageLayout) {
    stages.clear();
    for _ in 0..layout.substeps {
        add_stage(
            stages,
            StageKind::IntegrateVelocities,
            LaneWidth::Scalar,
            0..layout.bodies,
            BODIES_PER_BLOCK,
        );
        add_joint_stage(stages, StageKind::JointWarmStart, layout);
        add_constraint_stages(stages, StageKind::WarmStart, layout);
        add_joint_stage(stages, StageKind::JointSolveBiased, layout);
        add_constraint_stages(stages, StageKind::SolveBiased, layout);
        add_stage(
            stages,
            StageKind::IntegratePositions,
            LaneWidth::Scalar,
            0..layout.bodies,
            BODIES_PER_BLOCK,
        );
        add_joint_stage(stages, StageKind::JointSolveRelax, layout);
        add_constraint_stages(stages, StageKind::SolveRelax, layout);
    }
    add_constraint_stages(stages, StageKind::Restitution, layout);
}

/// Zeroes the progress counters of every stage, growing the list when needed.
pub(crate) fn reset_progress(progress: &mut Vec<StageProgress>, stage_count: usize) {
    if progress.len() < stage_count {
        progress.resize_with(stage_count, StageProgress::default);
    }
    for entry in progress.iter_mut() {
        *entry.next.get_mut() = 0;
        *entry.done.get_mut() = 0;
    }
}

/// Runs one constraint stage kind over a run of constraints or bundles. A body
/// kind does nothing.
#[inline(always)]
pub(crate) fn run_constraint_kind<F: Lane, const N: usize>(
    kind: StageKind,
    constraints: &mut [ContactConstraint<F, N>],
    states: &BodyStates,
    context: &solver::Context,
) {
    match kind {
        StageKind::WarmStart => {
            for c in constraints {
                warm_start_constraint(c, states);
            }
        }
        StageKind::SolveBiased => {
            for c in constraints {
                solve_constraint::<F, N, true>(c, states, context);
            }
        }
        StageKind::SolveRelax => {
            for c in constraints {
                solve_constraint::<F, N, false>(c, states, context);
            }
        }
        StageKind::Restitution => {
            for c in constraints {
                restitution_constraint(c, states, context);
            }
        }
        StageKind::IntegrateVelocities
        | StageKind::IntegratePositions
        | StageKind::JointWarmStart
        | StageKind::JointSolveBiased
        | StageKind::JointSolveRelax => {}
    }
}

/// The arrays the stage blocks read and write, shared by all threads.
#[derive(Clone, Copy)]
pub(crate) struct StageBlocks<'a> {
    /// Body states, written by slot.
    states: BodyStates<'a>,
    /// Body integration inputs and poses.
    props: shared::Slice<'a, BodyProps>,
    /// Constraints in entry order.
    scalars: shared::Slice<'a, ScalarConstraint>,
    /// Bundles of four contacts, colour by colour.
    wide4: shared::Slice<'a, Bundle4>,
    /// Bundles of eight contacts, colour by colour.
    wide8: shared::Slice<'a, Bundle8>,
    /// Joints in the order they are solved in.
    joints: shared::Slice<'a, crate::joint::Sim>,
    /// Step parameters.
    context: &'a solver::Context,
}

impl<'a> StageBlocks<'a> {
    /// Creates the shared view of one solve.
    pub(crate) fn new(
        states: BodyStates<'a>,
        props: &'a mut [BodyProps],
        constraints: ConstraintArrays<'a>,
        joints: &'a mut [crate::joint::Sim],
        context: &'a solver::Context,
    ) -> Self {
        Self {
            states,
            props: shared::Slice::new(props),
            scalars: shared::Slice::new(constraints.scalars),
            wide4: shared::Slice::new(constraints.wide4),
            wide8: shared::Slice::new(constraints.wide8),
            joints: shared::Slice::new(joints),
            context,
        }
    }

    /// Runs a constraint stage kind over a range of the scalar constraints or
    /// of the bundles of the width.
    ///
    /// # Safety
    ///
    /// No other thread may use a constraint of the range, and the constraints
    /// must share no writable body with those other threads run at the same
    /// time. Eight lane bundles require a CPU with AVX2.
    unsafe fn run_constraints(&self, kind: StageKind, width: LaneWidth, range: Range<usize>) {
        let (states, context) = (&self.states, self.context);
        match width {
            LaneWidth::Scalar => {
                let items = unsafe { self.scalars.range_mut(range) };
                run_constraint_kind(kind, items, states, context);
            }
            LaneWidth::Wide4 => {
                let items = unsafe { self.wide4.range_mut(range) };
                run_constraint_kind(kind, items, states, context);
            }
            LaneWidth::Wide8 => {
                let items = unsafe { self.wide8.range_mut(range) };
                unsafe { run_wide8(kind, items, states, context) };
            }
        }
    }

    /// Runs a joint stage kind over a range of the joints, in order.
    ///
    /// # Safety
    ///
    /// No other thread may use a joint of the range or a body of one while
    /// this runs, which holds because a joint stage is one block.
    unsafe fn run_joints(&self, kind: StageKind, range: Range<usize>) {
        let joints = unsafe { self.joints.range_mut(range) };
        let h = self.context.h;
        for joint in joints {
            match kind {
                StageKind::JointWarmStart => crate::joint::warm_start(joint, &self.states),
                StageKind::JointSolveBiased => crate::joint::solve(joint, &self.states, h, true),
                _ => crate::joint::solve(joint, &self.states, h, false),
            }
        }
    }

    /// Runs one block of a stage.
    ///
    /// # Safety
    ///
    /// Blocks of one stage may run at the same time on different threads, each
    /// block at most once. No block of another stage may run at the same time.
    /// The constraints of a colour share no writable body, the body stages
    /// split the bodies into disjoint ranges and a joint stage is one block,
    /// which is what makes the blocks of a stage independent. A stage of
    /// eight lane bundles requires a CPU with AVX2, which the width selection
    /// checks.
    unsafe fn run_block(&self, stage: &Stage, block: u32) {
        let begin = stage.begin + block as usize * stage.grain;
        let end = stage.end.min(begin + stage.grain);
        let context = self.context;
        match stage.kind {
            StageKind::IntegrateVelocities => {
                let states = unsafe { self.states.slots().range_mut(begin..end) };
                let props = unsafe { self.props.range(begin..end) };
                integrate_velocities(states, props, 0..end - begin, context.h);
            }
            StageKind::IntegratePositions => {
                let states = unsafe { self.states.slots().range_mut(begin..end) };
                let props = unsafe { self.props.range_mut(begin..end) };
                integrate_positions(states, props, 0..end - begin, context.h, context.inv_dt);
            }
            StageKind::WarmStart
            | StageKind::SolveBiased
            | StageKind::SolveRelax
            | StageKind::Restitution => unsafe {
                self.run_constraints(stage.kind, stage.width, begin..end);
            },
            StageKind::JointWarmStart
            | StageKind::JointSolveBiased
            | StageKind::JointSolveRelax => unsafe {
                self.run_joints(stage.kind, begin..end);
            },
        }
    }
}

/// The constraint arrays of a solve: the scalar constraints and the bundles of
/// each width, of which only the chosen width's is in use.
pub(crate) struct ConstraintArrays<'a> {
    /// Constraints in entry order.
    pub scalars: &'a mut [ScalarConstraint],
    /// Bundles of four contacts.
    pub wide4: &'a mut [Bundle4],
    /// Bundles of eight contacts.
    pub wide8: &'a mut [Bundle8],
}

/// Runs every stage on the calling thread, block after block.
///
/// Sound because one thread runs the blocks one at a time, so no two blocks
/// overlap.
pub(crate) fn run_stages_serial(stages: &[Stage], data: &StageBlocks) {
    for stage in stages {
        for block in 0..stage.blocks {
            unsafe { data.run_block(stage, block) };
        }
    }
}

/// Claims and runs the blocks of one stage until none are left.
///
/// Sound because each block index is handed out once by `next`, so no block
/// runs twice, and callers only move on to a later stage after `done` shows
/// that every block of this one has finished.
fn work_on_stage(stage: &Stage, progress: &StageProgress, data: &StageBlocks) {
    loop {
        let block = progress.next.fetch_add(1, Ordering::Relaxed);
        if block >= stage.blocks {
            return;
        }
        unsafe { data.run_block(stage, block) };
        progress.done.fetch_add(1, Ordering::Release);
    }
}

/// Steps through the stages as thread zero: runs its share of each one and
/// waits until every block of it has finished before announcing the next.
fn drive_stages(
    stages: &[Stage],
    progress: &[StageProgress],
    current: &AtomicU32,
    data: &StageBlocks,
) {
    for (index, stage) in stages.iter().enumerate() {
        if index != 0 {
            current.store(index as u32, Ordering::Release);
        }
        work_on_stage(stage, &progress[index], data);
        while progress[index].done.load(Ordering::Acquire) != stage.blocks {
            Pool::relax();
        }
    }
    current.store(stages.len() as u32, Ordering::Release);
}

/// Follows the stages announced by thread zero and runs its share of each,
/// until the last one is done.
fn follow_stages(
    stages: &[Stage],
    progress: &[StageProgress],
    current: &AtomicU32,
    data: &StageBlocks,
) {
    let stage_count = stages.len() as u32;
    let mut seen = NULL_INDEX;
    loop {
        let index = current.load(Ordering::Acquire);
        if index >= stage_count {
            return;
        }
        if index == seen {
            Pool::relax();
            continue;
        }
        seen = index;
        work_on_stage(&stages[index as usize], &progress[index as usize], data);
    }
}

/// Runs every stage as one job on the pool, with the calling thread as the
/// driver and the other threads following it.
pub(crate) fn run_stages_parallel(
    pool: &Pool,
    stages: &[Stage],
    progress: &[StageProgress],
    data: &StageBlocks,
) {
    let current = AtomicU32::new(0);
    pool.run(|worker| {
        if worker == 0 {
            drive_stages(stages, progress, &current, data);
        } else {
            follow_stages(stages, progress, &current, data);
        }
    });
}
