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
            let settings = &self.settings;
            let can_rest = settings.sleeping_enabled
                && body.can_sleep()
                && !exceeds(sleep_velocity, settings.sleep_velocity_threshold)
                && !exceeds(
                    angular_sleep_velocity,
                    settings.sleep_angular_velocity_threshold,
                );
            let sleep_time = WorldAccess::sleep_time_mut(body);
            if can_rest {
                *sleep_time += time.dt;
            } else {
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
            for position in (1..=self.awake_islands.len()).rev() {
                let id = self.awake_islands[position - 1];
                if self.island_awake[id as usize] == 0 {
                    self.try_sleep_island(id);
                }
            }
        } else {
            self.split_island_id = NULL_LINK;
        }
        stats.islands = self.live_islands;
    }
}
