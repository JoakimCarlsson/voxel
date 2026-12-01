//! Solver sets: islands going to sleep, sleeping sets waking, and the sleep
//! timers that decide between them.
#![allow(
    clippy::expect_used,
    reason = "the swap-removed lists are never empty while they hold a member, the same invariant the indexing around them relies on"
)]

use crate::contact::events;
use crate::world;
use std::mem;

use voxel_math::{Vec3, select_max};

use crate::body::WorldAccess;
use crate::contact::{AWAKE_SET, DISABLED_SET, NULL_LINK, list_remove};

use crate::world::{SleepingSet, StepTime};

/// Tells whether a measure is above a threshold; false for NaN, as a plain
/// comparison is.
fn exceeds(value: f32, threshold: f32) -> bool {
    value > threshold
}

/// How far above its sleep thresholds a body must move to restart its sleep
/// timer. Between the thresholds and this the timer holds, so a body that
/// jitters around a threshold still gets to sleep.
const RESET_FACTOR: f32 = 2.0;

/// What the angular velocity of a body that spins faster than its angular
/// threshold but whose surface barely moves is multiplied by each step. A
/// small piece rattling on its contacts spins quickly without going anywhere,
/// and its spin is not worth keeping a pile of a thousand awake for.
const SPIN_SETTLE_DAMPING: f32 = 0.9;

/// Seconds after which a body that is still awake and moving slower than
/// [`GIVE_UP_SPEED`] counts as at rest whatever its sleep thresholds say. A
/// body that something keeps pushing a little, a piece creeping on a slope or
/// a pile that never settles quite, would otherwise keep every body that
/// touches it awake for as long as the scene runs.
const GIVE_UP_SECONDS: f32 = 3.0;

/// The speed below which a body that has been awake for [`GIVE_UP_SECONDS`]
/// counts as at rest, in metres per second.
const GIVE_UP_SPEED: f32 = 0.5;

/// Seconds after which a body that is still awake is slowed down at speeds
/// that would not slow a body that has only just come into motion.
const LONG_SETTLE_SECONDS: f32 = 1.0;

/// The speed below which a body that has been awake that long is slowed down,
/// in metres per second.
const LONG_SETTLE_SPEED: f32 = 1.0;

/// What the velocity of a body that moves less than the reset limit is
/// multiplied by each step, which takes the energy out of the small cycles a
/// body can fall into on its contacts and lets it come to rest.
const SETTLE_DAMPING: f32 = 0.98;

/// Most the sleep thresholds are scaled by for a large island.
const MAX_THRESHOLD_SCALE: f32 = 3.0;

/// Bodies an island holds before its sleep thresholds start to grow.
const SMALL_ISLAND_BODIES: usize = 2;

/// Returns what the sleep thresholds are multiplied by for an island of this
/// many bodies: one for a small island, rising by a fifth for each body beyond
/// eight to three. A pile of a thousand bodies always has a few that move a
/// little, and one of them would otherwise keep all the others awake.
fn island_threshold_scale(bodies: usize) -> f32 {
    let beyond = bodies.saturating_sub(SMALL_ISLAND_BODIES) as f32;
    (1.0 + 0.2 * beyond).min(MAX_THRESHOLD_SCALE)
}

impl world::World {
    /// Moves an island into a new sleeping set unless it still needs
    /// splitting. Its bodies lose their velocities, its touching contacts
    /// leave the graph, and its other contacts become disabled when no awake
    /// body remains on them.
    pub(crate) fn try_sleep_island(&mut self, id: u32) {
        let island = &self.islands[id as usize];
        if island.remove_count > 0 && island.bodies.len() > 1 {
            return;
        }
        let set_id = match self.free_sets.pop() {
            Some(set_id) => set_id,
            None => {
                self.sleeping_sets.push(SleepingSet::default());
                (self.sleeping_sets.len() - 1) as u32
            }
        };
        self.sleeping_sets[set_id as usize] = SleepingSet::default();
        let island_bodies = mem::take(&mut self.islands[id as usize].bodies);
        let island_contacts = mem::take(&mut self.islands[id as usize].contacts);

        for &slot in &island_bodies {
            self.put_body_to_sleep(slot, set_id);
        }

        for link in &island_contacts {
            let contact_id = link.contact;
            self.contacts.graph_remove(contact_id);
            self.contacts.mark_awake(contact_id, false);
            let set = &mut self.sleeping_sets[set_id as usize];
            let contact = &mut self.contacts.contacts[contact_id as usize];
            contact.set = set_id;
            contact.local = set.contacts.len() as u32;
            set.contacts.push(contact_id);
            set.events.push(events::describe(contact, true));
            self.sleeping_touching += 1;
            self.sleeping_points += contact.manifold.point_count;
            self.awake_points = self
                .awake_points
                .saturating_sub(contact.manifold.point_count);
        }

        {
            let island = &mut self.islands[id as usize];
            island.bodies = island_bodies;
            island.contacts = island_contacts;
            let local = island.local;
            let last = *self
                .awake_islands
                .last()
                .expect("an awake island is listed");
            self.awake_islands[local as usize] = last;
            self.awake_islands.pop();
            if (local as usize) < self.awake_islands.len() {
                self.islands[last as usize].local = local;
            }
            let set = &mut self.sleeping_sets[set_id as usize];
            let moved = &mut self.islands[id as usize];
            moved.set = set_id;
            moved.local = set.islands.len() as u32;
            set.islands.push(id);
        }
        self.sleeping_body_count += self.sleeping_sets[set_id as usize].bodies.len() as u32;
        if self.split_island_id == id {
            self.split_island_id = NULL_LINK;
        }
    }

    /// Takes one body out of the awake list into a sleeping set, zeroing its
    /// velocities, and disables the non-touching contacts that no awake body
    /// holds any more.
    fn put_body_to_sleep(&mut self, slot: u32, set_id: u32) {
        let index = slot as usize;
        let local = self.bodies[index].local;
        let last = *self.awake_bodies.last().expect("an awake body is listed");
        self.awake_bodies[local as usize] = last;
        self.awake_bodies.pop();
        if (local as usize) < self.awake_bodies.len() {
            self.bodies[last as usize].local = local;
        }
        self.mark_changed(slot);
        let body = self.rigid_bodies.at_mut(self.bodies[index].handle);
        *WorldAccess::sleeping_mut(body) = true;
        *WorldAccess::linear_velocity_mut(body) = Vec3::ZERO;
        *WorldAccess::angular_velocity_mut(body) = Vec3::ZERO;
        *WorldAccess::sleep_velocity_mut(body) = 0.0;
        let set = &mut self.sleeping_sets[set_id as usize];
        let record = &mut self.bodies[index];
        record.set = set_id;
        record.local = set.bodies.len() as u32;
        set.bodies.push(slot);

        for edge in 0..self.bodies[index].edges.len() {
            let key = self.bodies[index].edges[edge];
            let contact_id = key >> 1;
            let contact = &self.contacts.contacts[contact_id as usize];
            if contact.color != NULL_LINK {
                continue;
            }
            let other = if key & 1 == 1 {
                self.bodies[contact.shape_a.rigid.index as usize].set
            } else if !contact.shape_b.is_static() {
                self.bodies[contact.shape_b.rigid.index as usize].set
            } else {
                NULL_LINK
            };
            if other == AWAKE_SET {
                continue;
            }
            list_remove(
                &mut self.contacts.awake_contacts,
                &mut self.contacts.contacts,
                contact_id,
            );
            self.contacts.disabled_add(contact_id);
        }
    }

    /// Returns a sleeping set to the awake state: bodies rejoin the awake
    /// list, disabled contacts become awake, touching contacts re-enter the
    /// graph and islands rejoin the awake islands.
    pub(crate) fn wake_set(&mut self, set_id: u32) {
        let set = mem::take(&mut self.sleeping_sets[set_id as usize]);
        for &slot in &set.bodies {
            let index = slot as usize;
            let record = &mut self.bodies[index];
            record.set = AWAKE_SET;
            record.local = self.awake_bodies.len() as u32;
            self.awake_bodies.push(slot);
            self.mark_changed(slot);
            let body = self.rigid_bodies.at_mut(self.bodies[index].handle);
            *WorldAccess::sleeping_mut(body) = false;
            *WorldAccess::sleep_time_mut(body) = 0.0;
            *WorldAccess::awake_time_mut(body) = 0.0;
            for edge in 0..self.bodies[index].edges.len() {
                let contact_id = self.bodies[index].edges[edge] >> 1;
                if self.contacts.contacts[contact_id as usize].set == DISABLED_SET {
                    list_remove(
                        &mut self.contacts.disabled_contacts,
                        &mut self.contacts.contacts,
                        contact_id,
                    );
                    self.contacts.awake_add(contact_id);
                }
            }
        }
        for &contact_id in &set.contacts {
            self.sleeping_touching -= 1;
            self.sleeping_points -= self.contacts.contacts[contact_id as usize]
                .manifold
                .point_count;
            self.contacts.graph_add(contact_id, self.bodies.len());
        }
        for &island_id in &set.islands {
            let island = &mut self.islands[island_id as usize];
            island.set = AWAKE_SET;
            island.local = self.awake_islands.len() as u32;
            self.awake_islands.push(island_id);
        }
        self.sleeping_body_count -= set.bodies.len() as u32;
        self.free_sets.push(set_id);
    }

    /// Puts an island whose bodies have all rested long enough to sleep. An
    /// island that lost a contact is split first, and the pieces sleep: a big
    /// pile always has a contact somewhere that comes and goes, and waiting
    /// for one step with none would be waiting for ever.
    fn sleep_resting_island(&mut self, id: u32) {
        let island = &self.islands[id as usize];
        if !island.alive || island.set != AWAKE_SET {
            return;
        }
        if island.remove_count == 0 || island.bodies.len() < 2 {
            self.try_sleep_island(id);
            return;
        }
        let bodies = island.bodies.clone();
        self.split_island(id);
        let mut pieces: Vec<u32> = bodies
            .iter()
            .map(|&slot| self.bodies[slot as usize].island)
            .collect();
        pieces.sort_unstable();
        pieces.dedup();
        for piece in pieces {
            if self.islands[piece as usize].alive && self.islands[piece as usize].set == AWAKE_SET {
                self.try_sleep_island(piece);
            }
        }
    }

    /// Puts the island of a body to sleep immediately, splitting it first if
    /// it still has removed contacts.
    pub(crate) fn force_sleep(&mut self, slot: u32) {
        let mut island_id = self.bodies[slot as usize].island;
        let island = &self.islands[island_id as usize];
        if island.remove_count > 0 && island.bodies.len() > 1 {
            self.split_island(island_id);
            island_id = self.bodies[slot as usize].island;
        }
        self.try_sleep_island(island_id);
    }

    /// Updates sleep timers, picks the island to split next step and sleeps
    /// the islands whose bodies all rested long enough.
    pub(crate) fn finalize_sleep(&mut self, time: StepTime, stats: &mut world::Stats) {
        if self.island_awake.len() < self.islands.len() {
            self.island_awake.resize(self.islands.len(), 0);
        }
        for &id in &self.awake_islands {
            self.island_awake[id as usize] = 0;
        }
        let mut candidate = NULL_LINK;
        let mut candidate_time = 0.0_f32;
        for index in 0..self.awake_bodies.len() {
            let slot = self.awake_bodies[index] as usize;
            let record_island = self.bodies[slot].island;
            let delta = self.deltas[index];
            let body = self.rigid_bodies.at_mut(self.bodies[slot].handle);
            let extent = WorldAccess::max_extent(body);
            let reach = extent.length();
            let velocity =
                body.linear_velocity().length() + body.angular_velocity().length() * reach;
            let axis = Vec3::new(delta.rotation.x, delta.rotation.y, delta.rotation.z);
            let angle = 2.0 * axis.length();
            let moved = delta.position.length() + 2.0 * angle * reach;
            let sleep_velocity = select_max(velocity, 0.5 * time.inv_dt * moved);
            let angular_sleep_velocity =
                select_max(body.angular_velocity().length(), angle * time.inv_dt);
            *WorldAccess::sleep_velocity_mut(body) = sleep_velocity;
            let awake_time = WorldAccess::awake_time_mut(body);
            *awake_time += time.dt;
            stats.longest_awake_seconds = stats.longest_awake_seconds.max(*awake_time);
            stats.long_awake_bodies += u32::from(*awake_time >= world::LONG_AWAKE_SECONDS);
            stats.fastest_speed = stats.fastest_speed.max(velocity);
            let settings = &self.settings;
            let relax = island_threshold_scale(self.islands[record_island as usize].bodies.len());
            let limit = settings.sleep_velocity_threshold * relax;
            let angular_limit = settings.sleep_angular_velocity_threshold * relax;
            let given_up = *WorldAccess::awake_time_mut(body) > GIVE_UP_SECONDS
                && sleep_velocity < GIVE_UP_SPEED;
            let moving = !given_up
                && (exceeds(sleep_velocity, limit)
                    || exceeds(angular_sleep_velocity, angular_limit));
            let moving_fast = exceeds(sleep_velocity, limit * RESET_FACTOR)
                || exceeds(angular_sleep_velocity, angular_limit * RESET_FACTOR);
            stats.moving_bodies += u32::from(moving);
            stats.bodies_that_cannot_sleep += u32::from(!body.can_sleep());
            if sleep_velocity > stats.busiest_body_speed {
                stats.busiest_body_speed = sleep_velocity;
                stats.busiest_body_position = body.position();
                stats.busiest_body_cells = body
                    .boxes()
                    .iter()
                    .filter_map(|shape| shape.voxels.as_ref())
                    .map(|voxels| voxels.solid_count())
                    .sum();
            }
            let allowed = settings.sleeping_enabled && body.can_sleep();
            let resting = allowed && !moving;
            let long_awake = *WorldAccess::awake_time_mut(body) > LONG_SETTLE_SECONDS
                && sleep_velocity < LONG_SETTLE_SPEED;
            if allowed && (!moving_fast || long_awake) {
                *WorldAccess::linear_velocity_mut(body) *= SETTLE_DAMPING;
                *WorldAccess::angular_velocity_mut(body) *= SETTLE_DAMPING;
            }
            if allowed
                && exceeds(angular_sleep_velocity, angular_limit)
                && sleep_velocity < limit * RESET_FACTOR
            {
                *WorldAccess::angular_velocity_mut(body) *= SPIN_SETTLE_DAMPING;
            }
            let sleep_time = WorldAccess::sleep_time_mut(body);
            if resting {
                *sleep_time += time.dt;
            } else if moving_fast || !allowed {
                *sleep_time = 0.0;
            }
            let sleep_time = *sleep_time;
            let island = &self.islands[record_island as usize];
            *WorldAccess::island_mut(body) = island.bodies[0];
            if sleep_time <= settings.time_to_sleep {
                self.island_awake[record_island as usize] = 1;
            } else if island.remove_count > 0
                && (sleep_time > candidate_time
                    || (sleep_time == candidate_time && record_island > candidate))
            {
                candidate = record_island;
                candidate_time = sleep_time;
            }
        }

        if self.settings.sleeping_enabled {
            self.split_island_id = candidate;
            let resting: Vec<u32> = self
                .awake_islands
                .iter()
                .rev()
                .copied()
                .filter(|&id| self.island_awake[id as usize] == 0)
                .collect();
            for id in resting {
                self.sleep_resting_island(id);
            }
        } else {
            self.split_island_id = NULL_LINK;
        }
        stats.islands = self.live_islands;
        stats.islands_awaiting_split = self
            .awake_islands
            .iter()
            .filter(|&&id| self.islands[id as usize].remove_count > 0)
            .count() as u32;
        stats.largest_island = self
            .awake_islands
            .iter()
            .map(|&id| self.islands[id as usize].bodies.len() as u32)
            .max()
            .unwrap_or(0);
    }
}
