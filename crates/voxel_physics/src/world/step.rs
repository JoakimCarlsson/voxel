//! The fixed step and its phase order.
#![allow(
    unsafe_code,
    clippy::undocumented_unsafe_blocks,
    reason = "raw pointers into the shared body arrays that the block decomposition keeps disjoint"
)]

use crate::contact;
use crate::contact::graph;
use crate::parallel::blocks;
use crate::parallel::shared;
use crate::profile;
use crate::solver;
use crate::world;
use std::time::Instant;

use voxel_math::select_min;

use crate::body::WorldAccess;
use crate::contact::{SoftnessParams, make_softness};

use crate::solver::{BodyDelta, BodyInput};
use crate::world::{StepTime, elapsed_ms};

/// Largest contact frequency as a fraction of the substep rate.
const MAX_CONTACT_HERTZ_FRACTION: f32 = 0.125;

/// Active bodies per block when their solver inputs are read and their
/// solved state is written back.
const BODY_GRAIN: usize = 256;

impl world::World {
    /// Advances the simulation by one fixed step.
    ///
    /// The phases run in this order: body changes, static body sync and proxy
    /// bounds; pair queries; narrowphase and touching changes; the pending
    /// island split; the solver; continuous collision; contact events; sleep.
    /// Statistics and the step index are updated last.
    pub fn step(&mut self) {
        self.sync_task_pool();
        let settings = self.settings;
        let dt = settings.fixed_step_seconds;
        let time = StepTime {
            dt,
            inv_dt: 1.0 / dt,
            h: dt / settings.substeps as f32,
        };
        let mut stats = world::Stats::default();
        for &handle in self.static_bodies.handles() {
            if self.static_bodies.at(handle).simulated() {
                stats.static_bodies += 1;
            }
        }

        self.timings = world::Timings::default();
        let step_mark = Instant::now();
        let mut mark = step_mark;
        self.process_body_changes();
        stats.awake_bodies = self.awake_bodies.len() as u32;
        stats.sleeping_bodies = self.sleeping_body_count;
        stats.inactive_bodies = (self.rigid_bodies.len() as u32)
            .wrapping_sub(stats.awake_bodies + stats.sleeping_bodies);
        self.sync_static_bodies(time);
        self.refresh_proxy_bounds();
        self.timings.broad_phase_ms = elapsed_ms(mark);

        mark = Instant::now();
        self.zone(profile::ZONE_UPDATE_PAIRS, Self::update_pairs);
        self.timings.pairs_ms = elapsed_ms(mark);

        mark = Instant::now();
        self.zone(profile::ZONE_COLLIDE, |world| world.collide(&mut stats));
        self.timings.collide_ms = elapsed_ms(mark);
        self.split_pending_island();

        self.solve_contacts(time, &mut stats);

        let finish_mark = Instant::now();
        if settings.continuous_enabled {
            mark = Instant::now();
            self.zone(profile::ZONE_CONTINUOUS, Self::apply_continuous);
            self.timings.continuous_ms = elapsed_ms(mark);
        }
        self.zone(profile::ZONE_CONTACT_EVENTS, Self::collect_contact_events);
        self.timings.finish_ms = elapsed_ms(finish_mark);

        mark = Instant::now();
        self.finalize_sleep(time, &mut stats);
        self.timings.sleep_ms = elapsed_ms(mark);

        self.fill_contact_stats(&mut stats);
        self.stats = stats;
        self.step_index += 1;
        self.timings.step_ms = elapsed_ms(step_mark);
        self.busy = world::busy_after(self.timings.step_ms, self.busy);
    }

    /// Fills the pair, touching contact and contact point counters from the
    /// contact tables, counting the points of touching contacts that are
    /// still awake.
    fn fill_contact_stats(&self, stats: &mut world::Stats) {
        stats.broad_phase_pairs =
            (self.contacts.contacts.len() - self.contacts.free_contacts.len()) as u32;
        stats.touching_contacts = self.contacts.graph.size() as u32 + self.sleeping_touching;
        stats.contact_points = self.sleeping_points + self.awake_points;
    }

    /// Builds the solver context of a step from the settings.
    fn solver_context(&self, time: StepTime) -> solver::Context {
        let settings = &self.settings;
        let inv_h = 1.0 / time.h;
        let contact_hertz = select_min(settings.contact_hertz, MAX_CONTACT_HERTZ_FRACTION * inv_h);
        solver::Context {
            dt: time.dt,
            inv_dt: time.inv_dt,
            h: time.h,
            inv_h,
            substeps: settings.substeps,
            gravity: settings.gravity,
            contact_softness: make_softness(&SoftnessParams {
                hertz: contact_hertz,
                damping_ratio: settings.contact_damping_ratio,
                h: time.h,
            }),
            static_softness: make_softness(&SoftnessParams {
                hertz: 2.0 * contact_hertz,
                damping_ratio: 0.5 * settings.contact_damping_ratio,
                h: time.h,
            }),
            push_out_speed: settings.contact_push_out_speed,
            restitution_threshold: settings.restitution_threshold,
            linear_slop: settings.linear_slop,
        }
    }

    /// Lists the awake bodies as the solver's active bodies, prepares the
    /// joints between them, solves every joint and touching contact, writes
    /// the solved velocities and poses back and clears the forces applied
    /// for the step. The bodies are read and written in blocks, on the pool
    /// when there are at least two of them.
    ///
    /// Sound because the active slots are distinct, so no two blocks reach
    /// the same input, slot index or body.
    fn solve_contacts(&mut self, time: StepTime, stats: &mut world::Stats) {
        let context = self.solver_context(time);
        self.active_slots.clear();
        self.active_slots.extend_from_slice(&self.awake_bodies);
        self.body_local.resize(self.bodies.len(), 0);
        let count = self.active_slots.len();
        self.body_inputs.resize(count, BodyInput::default());
        self.deltas.resize(count, BodyDelta::default());
        let pool = world::step_pool(&self.task_pool, count, self.busy);
        {
            let inputs = shared::Slice::new(&mut self.body_inputs);
            let local = shared::Slice::new(&mut self.body_local);
            let (slots, records, bodies) = (&self.active_slots, &self.bodies, &self.rigid_bodies);
            blocks::run_split(pool, count, BODY_GRAIN, |range| {
                for index in range {
                    let slot = slots[index] as usize;
                    let body = bodies.at(records[slot].handle);
                    unsafe {
                        *inputs.get_mut(index) = BodyInput::from_body(body);
                        *local.get_mut(slot) = index as u32;
                    }
                }
            });
        }
        let mut joints = std::mem::take(&mut self.joint_sims);
        self.prepare_joints(&mut joints, time.h);
        let largest_island = self
            .awake_islands
            .iter()
            .map(|&id| self.islands[id as usize].contacts.len())
            .max()
            .unwrap_or(0);
        let contact::Table {
            contacts, graph, ..
        } = &mut self.contacts;
        let colors: [&[u32]; graph::COLOR_COUNT as usize] =
            std::array::from_fn(|color| graph.contacts(color as u32));
        let mut inputs = solver::Inputs {
            contacts: contacts.as_mut_slice(),
            colors: &colors,
            body_local: &self.body_local,
            bodies: &self.body_inputs,
            static_motions: &self.static_motions,
            joints: &mut joints,
            deltas: &mut self.deltas,
            context,
            pool,
            largest_island,
        };
        self.contact_solver.solve(&mut inputs);
        stats.contact_colors = graph.used_colors();
        stats.solver_lanes = self.contact_solver.lanes();
        stats.overflow_contacts = graph.contacts(graph::OVERFLOW_COLOR).len() as u32;
        self.timings.prepare_ms = self.contact_solver.timings().prepare_ms;
        self.timings.solve_ms = self.contact_solver.timings().iterate_ms;
        self.timings.store_ms = self.contact_solver.timings().store_ms;

        let cells = shared::Slice::new(self.rigid_bodies.slots_mut());
        let (slots, records, solver) = (&self.active_slots, &self.bodies, &self.contact_solver);
        blocks::run_split(pool, count, BODY_GRAIN, |range| {
            for index in range {
                let handle = records[slots[index] as usize].handle;
                let cell = unsafe { cells.get_mut(handle.index as usize) };
                if let Some(body) = cell.value_mut(handle.generation) {
                    solver.write_back_body(index, body);
                    WorldAccess::clear_applied_forces(body);
                }
            }
        });
        self.store_joints(&joints);
        self.joint_sims = joints;
        for index in 0..self.active_slots.len() {
            self.mark_changed(self.active_slots[index]);
        }
    }
}
