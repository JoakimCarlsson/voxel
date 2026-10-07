//! World-level contact operations: creating and destroying contacts around
//! the table, and linking touching contacts into islands.
#![allow(
    clippy::expect_used,
    reason = "the swap-removed lists are never empty while they hold a member, the same invariant the indexing around them relies on"
)]

use crate::body::RigidHandle;
use crate::body::StaticHandle;
use crate::contact::{AWAKE_SET, DISABLED_SET, NULL_LINK, ProxyPair};
use crate::world;

use crate::world::ContactLink;

impl world::World {
    /// Creates a contact for a proxy pair and files it as awake when either
    /// body is awake and as disabled otherwise. Returns the contact id.
    pub(crate) fn create_contact(&mut self, pair: &ProxyPair) -> u32 {
        let shape_a = *self.broad_phase.shape(pair.a);
        let shape_b = *self.broad_phase.shape(pair.b);
        let a_awake = self.bodies[shape_a.rigid.index as usize].set == AWAKE_SET;
        let b_awake =
            !shape_b.is_static() && self.bodies[shape_b.rigid.index as usize].set == AWAKE_SET;
        self.contacts
            .create_contact(pair, shape_a, shape_b, a_awake || b_awake, &mut self.bodies)
    }

    /// Destroys a contact and releases it from every list it belongs to. When
    /// `wake` is set and the contact is linked, the sleeping sets of its
    /// bodies wake first.
    pub(crate) fn destroy_contact(&mut self, id: u32, wake: bool) {
        let contact = self.contacts.contacts[id as usize];
        for sibling in contact.siblings {
            if sibling != NULL_LINK {
                self.destroy_contact(sibling, wake);
            }
        }
        let slot_a = contact.shape_a.rigid.index;
        if wake && contact.linked {
            self.wake_set_of_slot(slot_a);
            if !contact.shape_b.is_static() {
                self.wake_set_of_slot(contact.shape_b.rigid.index);
            }
        }
        if self.contacts.contacts[id as usize].island != NULL_LINK {
            self.unlink_contact(id);
        }
        let contact = self.contacts.contacts[id as usize];
        let in_sleeping_set = contact.color == NULL_LINK
            && contact.set != AWAKE_SET
            && contact.set != DISABLED_SET
            && contact.set != NULL_LINK;
        if in_sleeping_set {
            let list = &mut self.sleeping_sets[contact.set as usize].contacts;
            self.contacts
                .destroy_contact(id, &mut self.bodies, Some(list));
            if contact.touching {
                self.sleeping_touching -= 1;
                self.sleeping_points -= contact.manifold.point_count;
            }
        } else {
            self.contacts.destroy_contact(id, &mut self.bodies, None);
        }
    }

    /// Destroys every contact of a rigid body, waking its neighbours.
    pub(crate) fn remove_rigid_contacts(&mut self, handle: RigidHandle) {
        let slot = handle.index as usize;
        if slot >= self.bodies.len() {
            return;
        }
        while let Some(&key) = self.bodies[slot].edges.last() {
            self.destroy_contact(key >> 1, true);
        }
    }

    /// Destroys every contact of a static body, waking its neighbours.
    pub(crate) fn remove_static_contacts(&mut self, handle: StaticHandle) {
        let slot = handle.index as usize;
        if slot >= self.contacts.static_edges.len() {
            return;
        }
        while let Some(&key) = self.contacts.static_edges[slot].last() {
            self.destroy_contact(key >> 1, true);
        }
    }

    /// Joins the islands of the bodies of a newly touching contact, waking
    /// sleeping sets first.
    pub(crate) fn link_contact(&mut self, id: u32) {
        let contact = self.contacts.contacts[id as usize];
        let slot_a = contact.shape_a.rigid.index;
        let slot_b = if contact.shape_b.is_static() {
            NULL_LINK
        } else {
            contact.shape_b.rigid.index
        };

        if slot_b != NULL_LINK {
            let set_a = self.bodies[slot_a as usize].set;
            let set_b = self.bodies[slot_b as usize].set;
            if set_a == AWAKE_SET && set_b != AWAKE_SET && set_b != NULL_LINK {
                self.wake_set(set_b);
            } else if set_b == AWAKE_SET && set_a != AWAKE_SET && set_a != NULL_LINK {
                self.wake_set(set_a);
            }
        }

        let island_a = self.bodies[slot_a as usize].island;
        let island_b = if slot_b == NULL_LINK {
            NULL_LINK
        } else {
            self.bodies[slot_b as usize].island
        };
        let merged = self.merge_islands(island_a, island_b);

        let island = &mut self.islands[merged as usize];
        let contact = &mut self.contacts.contacts[id as usize];
        contact.island = merged;
        contact.island_local = island.contacts.len() as u32;
        island.contacts.push(ContactLink {
            contact: id,
            body_a: slot_a,
            body_b: slot_b,
        });
        contact.linked = true;
    }

    /// Removes a contact from its island and counts the removal for later
    /// splitting.
    pub(crate) fn unlink_contact(&mut self, id: u32) {
        let contact = &mut self.contacts.contacts[id as usize];
        let island = &mut self.islands[contact.island as usize];
        let local = contact.island_local;
        let last = *island
            .contacts
            .last()
            .expect("an island that holds a contact is not empty");
        island.contacts[local as usize] = last;
        island.contacts.pop();
        island.remove_count += 1;
        contact.island = NULL_LINK;
        contact.island_local = NULL_LINK;
        contact.linked = false;
        if (local as usize) < island.contacts.len() {
            self.contacts.contacts[last.contact as usize].island_local = local;
        }
    }
}
