//! Batching small independent islands into SIMD jobs without global substep barriers.
#![allow(
    unsafe_code,
    clippy::undocumented_unsafe_blocks,
    reason = "each job owns distinct writable body, contact and constraint slots"
)]

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use crate::contact::{Contact, graph};
use crate::lane::Lane;
use crate::parallel::{blocks, shared};
use crate::solver::driver::store_constraints;
use crate::solver::packing::pack_bundle;
use crate::solver::{
    BodyProps, BodyStates, Bundle4, Bundle8, ConstraintEntry, ContactConstraint, Context,
    LaneWidth, ScalarConstraint, StageKind, integrate_positions, integrate_velocities,
    run_constraint_kind, run_wide8, store_constraint,
};
use voxel_tasks::Pool;

/// Contacts needed before independent island scheduling is considered.
const MIN_CONTACTS: usize = 512;

/// Largest island handled by the independent path.
const MAX_ISLAND_CONTACTS: usize = 128;

/// Approximate contacts per independent SIMD job.
const CONTACTS_PER_JOB: usize = 128;

/// Minimum number of independent islands that amortizes scheduling.
const MIN_ISLANDS: usize = 8;

/// Writable bodies and constraints of a batch of independent islands.
#[derive(Debug, Default)]
struct IslandJob {
    /// Body slots owned by this job.
    bodies: Vec<usize>,
    /// Scalar constraint indices in colour order, excluding overflow.
    constraints: Vec<usize>,
    /// Scalar overflow constraint indices in original order.
    overflow: Vec<usize>,
    /// First constraint of each colour and the end of the last colour.
    color_start: [usize; graph::OVERFLOW_COLOR as usize + 1],
    /// SIMD width used by this job.
    width: LaneWidth,
    /// Bundles of four contacts in colour order.
    wide4: Vec<Bundle4>,
    /// Bundles of eight contacts in colour order.
    wide8: Vec<Bundle8>,
}

/// Reusable partition of a solve into batches of small independent islands.
#[derive(Debug, Default)]
pub(crate) struct IslandPlan {
    /// Union-find parent of each writable body.
    parents: Vec<usize>,
    /// Contact count of each union-find root.
    counts: Vec<usize>,
    /// Body count of each union-find root.
    body_counts: Vec<usize>,
    /// Job slot of each root.
    slots: Vec<usize>,
    /// Reusable job storage.
    jobs: Vec<IslandJob>,
    /// Island roots ordered by descending cost.
    order: Vec<usize>,
    /// Least-loaded jobs, with ties resolved by job index.
    loads: BinaryHeap<Reverse<(usize, usize)>>,
    /// Number of live jobs.
    count: usize,
}

impl IslandPlan {
    /// Tells whether a solve whose largest group of bodies joined by
    /// contacts holds at most `largest` contacts can be made of groups small
    /// enough to batch; zero stands for a bound that is not known.
    pub(crate) const fn may_fit(largest: usize) -> bool {
        largest <= MAX_ISLAND_CONTACTS
    }

    /// Partitions a large solve only when all its islands are small.
    pub(crate) fn build(
        &mut self,
        bodies: usize,
        entries: &[ConstraintEntry],
        color_start: &[u32; graph::COLOR_COUNT as usize + 1],
    ) -> bool {
        self.count = 0;
        self.order.clear();
        let colors = color_start
            .windows(2)
            .filter(|pair| pair[0] != pair[1])
            .count();
        if entries.len() < MIN_CONTACTS || colors < 3 {
            return false;
        }
        self.parents.clear();
        self.parents.extend(0..bodies);
        for entry in entries {
            if !entry.b_fixed {
                let a = find_root(&mut self.parents, entry.body_a as usize);
                let b = find_root(&mut self.parents, entry.body_b as usize);
                self.parents[a.max(b)] = a.min(b);
            }
        }
        self.counts.clear();
        self.counts.resize(bodies, 0);
        for entry in entries {
            let root = find_root(&mut self.parents, entry.body_a as usize);
            self.counts[root] += 1;
            if self.counts[root] > MAX_ISLAND_CONTACTS {
                return false;
            }
        }
        self.body_counts.clear();
        self.body_counts.resize(bodies, 0);
        for body in 0..bodies {
            let root = find_root(&mut self.parents, body);
            if self.body_counts[root] == 0 {
                self.order.push(root);
            }
            self.body_counts[root] += 1;
        }
        if self.order.len() < MIN_ISLANDS {
            return false;
        }
        self.order
            .sort_by_key(|&root| Reverse(self.counts[root] * 4 + self.body_counts[root]));
        self.count = (entries.len() * 4 + bodies)
            .div_ceil(CONTACTS_PER_JOB * 4)
            .min(self.order.len());
        self.jobs
            .resize_with(self.jobs.len().max(self.count), IslandJob::default);
        self.loads.clear();
        for (slot, job) in self.jobs[..self.count].iter_mut().enumerate() {
            job.bodies.clear();
            job.constraints.clear();
            job.overflow.clear();
            self.loads.push(Reverse((0, slot)));
        }
        self.slots.clear();
        self.slots.resize(bodies, usize::MAX);
        for &root in &self.order {
            let Some(mut load) = self.loads.peek_mut() else {
                self.count = 0;
                return false;
            };
            let Reverse((cost, slot)) = *load;
            self.slots[root] = slot;
            *load = Reverse((cost + self.counts[root] * 4 + self.body_counts[root], slot));
        }
        for body in 0..bodies {
            self.jobs[self.slots[self.parents[body]]].bodies.push(body);
        }
        for color in 0..graph::OVERFLOW_COLOR as usize {
            for job in &mut self.jobs[..self.count] {
                job.color_start[color] = job.constraints.len();
            }
            let first = color_start[color] as usize;
            let last = color_start[color + 1] as usize;
            for (offset, entry) in entries[first..last].iter().enumerate() {
                let slot = self.slots[self.parents[entry.body_a as usize]];
                self.jobs[slot].constraints.push(first + offset);
            }
        }
        for job in &mut self.jobs[..self.count] {
            job.color_start[graph::OVERFLOW_COLOR as usize] = job.constraints.len();
        }
        let overflow = color_start[graph::OVERFLOW_COLOR as usize] as usize;
        for (offset, entry) in entries[overflow..].iter().enumerate() {
            let slot = self.slots[self.parents[entry.body_a as usize]];
            self.jobs[slot].overflow.push(overflow + offset);
        }
        true
    }

    /// Packs each job's colours independently, retaining the requested SIMD width.
    pub(crate) fn pack(
        &mut self,
        pool: Option<&Pool>,
        scalars: &[ScalarConstraint],
        width: LaneWidth,
        dummy: u32,
    ) {
        let jobs = shared::Slice::new(&mut self.jobs[..self.count]);
        blocks::run(pool, self.count, 1, |range| {
            for index in range {
                let job = unsafe { jobs.get_mut(index) };
                job.width = width;
                match width {
                    LaneWidth::Scalar => {}
                    LaneWidth::Wide4 => pack_job(
                        &mut job.wide4,
                        scalars,
                        &job.constraints,
                        &job.color_start,
                        dummy,
                    ),
                    LaneWidth::Wide8 => pack_job(
                        &mut job.wide8,
                        scalars,
                        &job.constraints,
                        &job.color_start,
                        dummy,
                    ),
                }
            }
        });
    }

    /// Runs each job's complete substeps and restitution without global barriers.
    ///
    /// # Safety
    ///
    /// Arrays must match the entries passed to `build`, and AVX2 jobs require AVX2 support.
    pub(crate) unsafe fn run(
        &mut self,
        pool: Option<&Pool>,
        states: &BodyStates,
        props: &mut [BodyProps],
        constraints: &mut [ScalarConstraint],
        context: &Context,
    ) {
        let props = shared::Slice::new(props);
        let constraints = shared::Slice::new(constraints);
        let jobs = shared::Slice::new(&mut self.jobs[..self.count]);
        blocks::run(pool, self.count, 1, |range| {
            for slot in range {
                let job = unsafe { jobs.get_mut(slot) };
                job.run(states, &props, &constraints, context);
            }
        });
    }

    /// Stores non-overflow impulses from the jobs into their distinct contacts.
    pub(crate) fn store(
        &self,
        pool: Option<&Pool>,
        scalars: &[ScalarConstraint],
        contacts: &shared::Slice<Contact>,
    ) {
        blocks::run(pool, self.count, 1, |range| {
            for job in &self.jobs[range] {
                match job.width {
                    LaneWidth::Scalar => {
                        for &index in &job.constraints {
                            let constraint = &scalars[index];
                            let contact =
                                unsafe { contacts.get_mut(constraint.contact[0] as usize) };
                            store_constraint(constraint, 0, contact);
                        }
                    }
                    LaneWidth::Wide4 => store_constraints(&job.wide4, contacts),
                    LaneWidth::Wide8 => store_constraints(&job.wide8, contacts),
                }
            }
        });
    }
}

impl IslandJob {
    /// Advances the bodies and constraints owned exclusively by this job.
    fn run(
        &mut self,
        states: &BodyStates,
        props: &shared::Slice<BodyProps>,
        constraints: &shared::Slice<ScalarConstraint>,
        context: &Context,
    ) {
        for _ in 0..context.substeps {
            for &slot in &self.bodies {
                let state = unsafe { states.slots().range_mut(slot..slot + 1) };
                let body = unsafe { props.range(slot..slot + 1) };
                integrate_velocities(state, body, 0..1, context.h);
            }
            self.run_constraints(StageKind::WarmStart, states, constraints, context);
            self.run_constraints(StageKind::SolveBiased, states, constraints, context);
            for &slot in &self.bodies {
                let state = unsafe { states.slots().range_mut(slot..slot + 1) };
                let body = unsafe { props.range_mut(slot..slot + 1) };
                integrate_positions(state, body, 0..1, context.h, context.inv_dt);
            }
            self.run_constraints(StageKind::SolveRelax, states, constraints, context);
        }
        self.run_constraints(StageKind::Restitution, states, constraints, context);
    }

    /// Runs overflow first, then the colours in their original order within this job.
    fn run_constraints(
        &mut self,
        kind: StageKind,
        states: &BodyStates,
        constraints: &shared::Slice<ScalarConstraint>,
        context: &Context,
    ) {
        for &index in &self.overflow {
            let constraint = unsafe { constraints.range_mut(index..index + 1) };
            run_constraint_kind(kind, constraint, states, context);
        }
        match self.width {
            LaneWidth::Scalar => {
                for &index in &self.constraints {
                    let constraint = unsafe { constraints.range_mut(index..index + 1) };
                    run_constraint_kind(kind, constraint, states, context);
                }
            }
            LaneWidth::Wide4 => run_constraint_kind(kind, &mut self.wide4, states, context),
            LaneWidth::Wide8 => unsafe {
                run_wide8(kind, &mut self.wide8, states, context);
            },
        }
    }
}

/// Packs colour-ordered scalar indices into bundles without mixing colours.
fn pack_job<F: Lane, const N: usize>(
    storage: &mut Vec<ContactConstraint<F, N>>,
    scalars: &[ScalarConstraint],
    indices: &[usize],
    starts: &[usize; graph::OVERFLOW_COLOR as usize + 1],
    dummy: u32,
) {
    storage.clear();
    let mut members = [ScalarConstraint::default(); N];
    for color in 0..graph::OVERFLOW_COLOR as usize {
        for chunk in indices[starts[color]..starts[color + 1]].chunks(N) {
            for (target, &index) in members.iter_mut().zip(chunk) {
                *target = scalars[index];
            }
            storage.push(pack_bundle(&members[..chunk.len()], dummy));
        }
    }
}

/// Finds and compresses the union-find root of a writable body.
fn find_root(parents: &mut [usize], mut body: usize) -> usize {
    let start = body;
    while parents[body] != body {
        body = parents[body];
    }
    let root = body;
    body = start;
    while parents[body] != body {
        let next = parents[body];
        parents[body] = root;
        body = next;
    }
    root
}
