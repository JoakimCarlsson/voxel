//! Body activation, body change processing and the persistent islands:
//! creating, merging and lazily splitting them.
#![allow(
    clippy::expect_used,
    reason = "the swap-removed lists are never empty while they hold a member, the same invariant the indexing around them relies on"
)]

use crate::body::RigidHandle;
use crate::world;
use std::mem;

use crate::body::WorldAccess;
use crate::contact::{AWAKE_SET, NULL_LINK};

use crate::world::{BodyRecord, Island, destroy_proxies};

impl world::World {
    /// Creates a rigid body and registers it with the world, activating it
    /// when it is simulated.
    pub(crate) fn create_body(&mut self) -> RigidHandle {
        let handle = self.rigid_bodies.emplace(Default::default());
        let slot = handle.index as usize;
        if self.bodies.len() <= slot {
            self.bodies.resize_with(slot + 1, BodyRecord::default);
        }
        self.bodies[slot] = BodyRecord {
            handle,
            alive: true,
            ..BodyRecord::default()
        };
        let body = self.rigid_bodies.at_mut(handle);
        WorldAccess::attach_change_log(body, &self.change_log, handle.index);
        if body.simulated() {
            self.activate_body(handle.index);
        }
        handle
    }

    /// Removes a rigid body together with its proxies, contacts and joints.
    pub(crate) fn destroy_body(&mut self, handle: RigidHandle) {
        let slot = handle.index as usize;
        self.remove_rigid_joints(handle);
        self.deactivate_body(handle.index);
        if let Some(entry) = self.rigid_proxies.get_mut(slot) {
            destroy_proxies(&mut self.broad_phase, entry);
        }
        WorldAccess::detach_change_log(self.rigid_bodies.at_mut(handle));
        let _ = self.rigid_bodies.erase(handle);
        self.bodies[slot] = BodyRecord::default();
    }

    /// Adds a body to the awake set in a fresh island, which is merged
    /// with those of the rigid bodies it is joined to.
    pub(crate) fn activate_body(&mut self, slot: u32) {
        let record = &mut self.bodies[slot as usize];
        record.set = AWAKE_SET;
        record.local = self.awake_bodies.len() as u32;
        self.awake_bodies.push(slot);
        let island_id = self.create_island(AWAKE_SET);
        let record = &mut self.bodies[slot as usize];
        record.island = island_id;
        record.island_local = 0;
        self.islands[island_id as usize].bodies.push(slot);
        self.join_island_of_joints(slot);
    }

    /// Removes a body from simulation, waking its set and dropping its
    /// contacts.
    pub(crate) fn deactivate_body(&mut self, slot: u32) {
        let index = slot as usize;
        let set = self.bodies[index].set;
        if set != NULL_LINK && set != AWAKE_SET {
            self.wake_set(set);
        }
        self.remove_rigid_contacts(self.bodies[index].handle);
        if self.bodies[index].set == NULL_LINK {
            return;
        }

        let record = &self.bodies[index];
        let (island_id, island_local) = (record.island, record.island_local);
        let island = &mut self.islands[island_id as usize];
        let last_body = *island.bodies.last().expect("an island has bodies");
        island.bodies[island_local as usize] = last_body;
        island.bodies.pop();
        let emptied = island.bodies.is_empty();
        if (island_local as usize) < island.bodies.len() {
            self.bodies[last_body as usize].island_local = island_local;
        }
        if emptied {
            self.destroy_island(island_id);
        }

        let local = self.bodies[index].local;
        let last_awake = *self.awake_bodies.last().expect("the awake list has bodies");
        self.awake_bodies[local as usize] = last_awake;
        self.awake_bodies.pop();
        if (local as usize) < self.awake_bodies.len() {
            self.bodies[last_awake as usize].local = local;
        }
        let record = &mut self.bodies[index];
        record.set = NULL_LINK;
        record.local = NULL_LINK;
        record.island = NULL_LINK;
        record.island_local = NULL_LINK;
    }

    /// Applies logged body changes in slot order: mass refresh, activation,
    /// wake or sleep, and proxy sync.
    pub(crate) fn process_body_changes(&mut self) {
        if self.change_log.is_empty() {
            return;
        }
        let mut pending = self.change_log.take();
        pending.sort_unstable();
        for slot in pending {
            let index = slot as usize;
            if index >= self.bodies.len() || !self.bodies[index].alive {
                continue;
            }
            self.mark_changed(slot);
            let handle = self.bodies[index].handle;
            let body = self.rigid_bodies.at_mut(handle);
            *WorldAccess::logged_mut(body) = false;
            WorldAccess::refresh_mass_properties(body);
            let simulated = body.simulated();
            let has_set = self.bodies[index].set != NULL_LINK;
            if simulated && !has_set {
                self.activate_body(slot);
            } else if !simulated && has_set {
                let was_sleeping = self.rigid_bodies.at(handle).sleeping();
                self.deactivate_body(slot);
                *WorldAccess::sleeping_mut(self.rigid_bodies.at_mut(handle)) = was_sleeping;
            }
            if simulated {
                let sleeping = self.rigid_bodies.at(handle).sleeping();
                let set = self.bodies[index].set;
                if !sleeping && set != AWAKE_SET {
                    self.wake_set(set);
                } else if sleeping && set == AWAKE_SET {
                    self.force_sleep(slot);
                }
            }
            self.sync_rigid_proxies(handle);
        }
    }

    /// Brings bodies, static proxies and proxy bounds up to date so spatial
    /// queries are valid.
    pub(crate) fn prepare_queries(&mut self) {
        self.process_body_changes();
        for position in 0..self.static_bodies.handles().len() {
            let handle = self.static_bodies.handles()[position];
            self.sync_static_proxies(handle);
        }
        self.refresh_proxy_bounds();
    }

    /// Creates an empty island in a set and returns its id.
    pub(crate) fn create_island(&mut self, set: u32) -> u32 {
        let id = match self.free_islands.pop() {
            Some(id) => id,
            None => {
                self.islands.push(Island::default());
                (self.islands.len() - 1) as u32
            }
        };
        let mut island = Island {
            alive: true,
            set,
            ..Island::default()
        };
        if set == AWAKE_SET {
            island.local = self.awake_islands.len() as u32;
            self.awake_islands.push(id);
        }
        self.islands[id as usize] = island;
        self.live_islands += 1;
        id
    }

    /// Removes an island from its set and recycles its id.
    pub(crate) fn destroy_island(&mut self, id: u32) {
        if self.split_island_id == id {
            self.split_island_id = NULL_LINK;
        }
        let (set, local) = {
            let island = &self.islands[id as usize];
            (island.set, island.local)
        };
        let list = if set == AWAKE_SET {
            &mut self.awake_islands
        } else {
            &mut self.sleeping_sets[set as usize].islands
        };
        let last = *list.last().expect("an island list holds its islands");
        list[local as usize] = last;
        list.pop();
        if (local as usize) < list.len() {
            self.islands[last as usize].local = local;
        }
        self.islands[id as usize] = Island::default();
        self.free_islands.push(id);
        self.live_islands -= 1;
    }

    /// Merges two islands into the larger one and returns its id; the first
    /// wins a tie. A null island is absorbed by the other.
    pub(crate) fn merge_islands(&mut self, a: u32, b: u32) -> u32 {
        if a == b {
            return a;
        }
        if a == NULL_LINK {
            return b;
        }
        if b == NULL_LINK {
            return a;
        }
        let (mut big, mut small) = (a, b);
        if self.islands[a as usize].bodies.len() < self.islands[b as usize].bodies.len() {
            mem::swap(&mut big, &mut small);
        }
        let small_island = mem::take(&mut self.islands[small as usize]);
        for &slot in &small_island.bodies {
            let big_island = &mut self.islands[big as usize];
            let record = &mut self.bodies[slot as usize];
            record.island = big;
            record.island_local = big_island.bodies.len() as u32;
            big_island.bodies.push(slot);
        }
        for link in &small_island.contacts {
            let big_island = &mut self.islands[big as usize];
            let contact = &mut self.contacts.contacts[link.contact as usize];
            contact.island = big;
            contact.island_local = big_island.contacts.len() as u32;
            big_island.contacts.push(*link);
        }
        self.islands[big as usize].remove_count += small_island.remove_count;
        self.islands[small as usize] = Island {
            bodies: Vec::new(),
            contacts: Vec::new(),
            ..small_island
        };
        self.destroy_island(small);
        big
    }

    /// Splits an island into its connected components with a union-find over
    /// its touching contacts and the joints of its bodies. The island stays
    /// as it is when it is connected.
    pub(crate) fn split_island(&mut self, base_id: u32) {
        let base_bodies = mem::take(&mut self.islands[base_id as usize].bodies);
        let base_contacts = mem::take(&mut self.islands[base_id as usize].contacts);
        let count = base_bodies.len();
        let mut forest = UnionFind::new(count);
        for link in &base_contacts {
            if link.body_b == NULL_LINK {
                continue;
            }
            let a = self.bodies[link.body_a as usize].island_local;
            let b = self.bodies[link.body_b as usize].island_local;
            forest.join(a, b);
        }
        for (index, &slot) in base_bodies.iter().enumerate() {
            for &joint in &self.bodies[slot as usize].joints {
                let other = self
                    .joined_rigid(joint, slot)
                    .map(|other| &self.bodies[other as usize])
                    .filter(|other| other.island == base_id);
                if let Some(other) = other {
                    forest.join(index as u32, other.island_local);
                }
            }
        }

        let mut components = 0;
        for i in 0..count as u32 {
            forest.parents[i as usize] = forest.find(i);
            components += u32::from(forest.parents[i as usize] == i);
        }
        if components == 1 {
            let island = &mut self.islands[base_id as usize];
            island.bodies = base_bodies;
            island.contacts = base_contacts;
            island.remove_count = 0;
            return;
        }

        let mut root_island = vec![NULL_LINK; count];
        let mut island_ids: Vec<u32> = Vec::with_capacity(components as usize);
        for (i, root) in root_island.iter_mut().enumerate() {
            if forest.parents[i] == i as u32 {
                *root = island_ids.len() as u32;
                island_ids.push(self.create_island(AWAKE_SET));
            }
        }
        for (i, &slot) in base_bodies.iter().enumerate() {
            let target = island_ids[root_island[forest.parents[i] as usize] as usize];
            let island = &mut self.islands[target as usize];
            let record = &mut self.bodies[slot as usize];
            record.island = target;
            record.island_local = island.bodies.len() as u32;
            island.bodies.push(slot);
        }
        for link in &base_contacts {
            let target = self.bodies[link.body_a as usize].island;
            let island = &mut self.islands[target as usize];
            let contact = &mut self.contacts.contacts[link.contact as usize];
            contact.island = target;
            contact.island_local = island.contacts.len() as u32;
            island.contacts.push(*link);
        }
        self.destroy_island(base_id);
    }

    /// Splits the island chosen by the last sleep pass if it still has
    /// removed contacts.
    pub(crate) fn split_pending_island(&mut self) {
        let id = self.split_island_id;
        self.split_island_id = NULL_LINK;
        if id == NULL_LINK || id as usize >= self.islands.len() {
            return;
        }
        let island = &self.islands[id as usize];
        if !island.alive || island.set != AWAKE_SET || island.remove_count == 0 {
            return;
        }
        self.split_island(id);
    }
}

/// Union-find over island body indices with rank and path halving, as the
/// island split uses it.
struct UnionFind {
    /// Parent of each node.
    parents: Vec<u32>,
    /// Rank of each root.
    ranks: Vec<u32>,
}

impl UnionFind {
    /// Creates a forest of `count` singleton nodes.
    fn new(count: usize) -> Self {
        Self {
            parents: (0..count as u32).collect(),
            ranks: vec![0; count],
        }
    }

    /// Finds the root of a node, halving the path on the way.
    fn find(&mut self, mut node: u32) -> u32 {
        while self.parents[node as usize] != node {
            self.parents[node as usize] = self.parents[self.parents[node as usize] as usize];
            node = self.parents[node as usize];
        }
        node
    }

    /// Joins the sets of two nodes by rank; the first root wins a tie.
    fn join(&mut self, a: u32, b: u32) {
        let mut root_a = self.find(a);
        let mut root_b = self.find(b);
        if root_a == root_b {
            return;
        }
        if self.ranks[root_a as usize] < self.ranks[root_b as usize] {
            mem::swap(&mut root_a, &mut root_b);
        }
        self.parents[root_b as usize] = root_a;
        if self.ranks[root_a as usize] == self.ranks[root_b as usize] {
            self.ranks[root_a as usize] += 1;
        }
    }
}
