//! The storage of contacts and the lists that file them: edge lists on the
//! shapes' bodies, the awake and disabled lists, the awake bitmap and the
//! constraint graph.
//!
//! This is the part of contact handling that does not own bodies,
//! islands or solver sets. Where a step reads or changes world state, the
//! caller does that step in the same order, around the calls here:
//!
//! * Creating a contact needs to know whether either body is awake, which the
//!   caller reads from its body records and passes as `awake`.
//! * Destroying a contact first wakes the sleeping sets of its bodies when
//!   asked to and the contact is linked, then unlinks it from its island when
//!   it has one, and decrements its sleeping counters when the contact sits in
//!   a sleeping set and is touching; only then does it call
//!   [`Table::destroy_contact`], passing the contact list of that
//!   sleeping set.
//! * Linking and unlinking contacts in islands stay with the islands.
//!
//! The pair index is a hash map used only for lookup, insertion and removal,
//! never iterated, so no hash order reaches the simulation.
#![allow(
    clippy::expect_used,
    reason = "the swap-removed lists are never empty while they hold a member, the same invariant the indexing around them relies on"
)]

use crate::contact;
use crate::contact::graph;
use crate::shape;
use crate::shape::pair_key;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

/// Hashes the packed shape pair keys of the pair index with one multiply
/// and a fold of the high bits into the low ones: the keys are already
/// distinct numbers, so the keyed hashing of the standard map buys nothing
/// but time on the lookups the pair search makes for every candidate.
#[derive(Clone, Copy, Debug, Default)]
pub struct PairHasher {
    /// The hash so far.
    state: u64,
}

impl Hasher for PairHasher {
    /// Returns the hash.
    fn finish(&self) -> u64 {
        self.state
    }

    /// Mixes in bytes, for keys other than a `u64`.
    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.write_u64(u64::from(byte));
        }
    }

    /// Mixes in a key.
    fn write_u64(&mut self, value: u64) {
        let mixed = (self.state ^ value).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        self.state = mixed ^ (mixed >> 32);
    }
}

use crate::collision::ProxyId;
use crate::contact::{AWAKE_SET, Contact, DISABLED_SET, NULL_LINK};

/// Which shape of a contact an edge entry refers to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdgeSide {
    /// The first shape.
    A = 0,
    /// The second shape.
    B = 1,
}

/// A candidate proxy pair with its packed shape pair key.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProxyPair {
    /// Proxy of the first shape.
    pub a: ProxyId,
    /// Proxy of the second shape.
    pub b: ProxyId,
    /// Order-independent key of the shape pair.
    pub key: u64,
}

/// Access to the contact edge lists kept on each rigid body slot.
pub trait RigidEdgeLists {
    /// Returns the edge list of a rigid body slot. An entry is
    /// `(contact id << 1) | side`.
    fn rigid_edges_mut(&mut self, slot: u32) -> &mut Vec<u32>;
}

/// Contact storage and the lists that file contacts.
#[derive(Debug, Default)]
pub struct Table {
    /// Every contact slot, live or free, indexed by contact id.
    pub contacts: Vec<Contact>,
    /// Free contact ids, reused last in first out.
    pub free_contacts: Vec<u32>,
    /// Contact id of each shape pair key.
    pub contact_index: HashMap<u64, u32, BuildHasherDefault<PairHasher>>,
    /// Contacts in the awake set that are not in the graph.
    pub awake_contacts: Vec<u32>,
    /// One bit per contact id: set while the contact is awake.
    pub awake_bits: Vec<u64>,
    /// Contacts with no awake body that are not touching.
    pub disabled_contacts: Vec<u32>,
    /// Touching awake contacts, coloured.
    pub graph: contact::Graph,
    /// Edge lists of the static bodies, indexed by static body slot.
    pub static_edges: Vec<Vec<u32>>,
}

/// Returns the edge list of the body that owns a shape.
fn edge_list<'a, R: RigidEdgeLists + ?Sized>(
    static_edges: &'a mut Vec<Vec<u32>>,
    rigid: &'a mut R,
    shape: shape::Ref,
) -> &'a mut Vec<u32> {
    if shape.is_static() {
        let index = shape.fixed.index as usize;
        if static_edges.len() <= index {
            static_edges.resize_with(index + 1, Vec::new);
        }
        return &mut static_edges[index];
    }
    rigid.rigid_edges_mut(shape.rigid.index)
}

/// Swap-removes a contact from the list that holds it, fixing the `local` of
/// the contact that moved into its place.
pub fn list_remove(list: &mut Vec<u32>, contacts: &mut [Contact], id: u32) {
    let local = contacts[id as usize].local;
    let last = *list
        .last()
        .expect("a list that holds a contact is not empty");
    list[local as usize] = last;
    list.pop();
    if (local as usize) < list.len() {
        contacts[last as usize].local = local;
    }
    contacts[id as usize].local = NULL_LINK;
}

/// Sets or clears a bit of a bitmap, growing it to hold the bit.
fn mark_bit(bits: &mut Vec<u64>, id: u32, awake: bool) {
    let word = (id / 64) as usize;
    if bits.len() <= word {
        bits.resize(word + 1, 0);
    }
    let bit = 1_u64 << (id % 64);
    if awake {
        bits[word] |= bit;
    } else {
        bits[word] &= !bit;
    }
}

impl Table {
    /// Creates an empty table.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the edge list of a static body slot, growing the table to hold
    /// it.
    pub fn static_edges_mut(&mut self, index: u32) -> &mut Vec<u32> {
        let index = index as usize;
        if self.static_edges.len() <= index {
            self.static_edges.resize_with(index + 1, Vec::new);
        }
        &mut self.static_edges[index]
    }

    /// Appends a contact to the edge list of one of its shapes.
    pub fn add_edge<R: RigidEdgeLists + ?Sized>(&mut self, id: u32, side: EdgeSide, rigid: &mut R) {
        let Self {
            contacts,
            static_edges,
            ..
        } = self;
        let contact = &mut contacts[id as usize];
        let index = side as usize;
        let shape = if index == 0 {
            contact.shape_a
        } else {
            contact.shape_b
        };
        let list = edge_list(static_edges, rigid, shape);
        contact.edge_local[index] = list.len() as u32;
        list.push((id << 1) | index as u32);
    }

    /// Removes a contact from the edge list of one of its shapes, swapping the
    /// last entry into the gap.
    pub fn remove_edge<R: RigidEdgeLists + ?Sized>(
        &mut self,
        id: u32,
        side: EdgeSide,
        rigid: &mut R,
    ) {
        let Self {
            contacts,
            static_edges,
            ..
        } = self;
        let index = side as usize;
        let contact = contacts[id as usize];
        let shape = if index == 0 {
            contact.shape_a
        } else {
            contact.shape_b
        };
        let list = edge_list(static_edges, rigid, shape);
        let local = contact.edge_local[index];
        let last = *list
            .last()
            .expect("an edge list that holds a contact is not empty");
        list[local as usize] = last;
        list.pop();
        if (local as usize) < list.len() {
            contacts[(last >> 1) as usize].edge_local[(last & 1) as usize] = local;
        }
        contacts[id as usize].edge_local[index] = NULL_LINK;
    }

    /// Sets or clears the contact bit in the awake bitmap. A contact another
    /// contact owns never has its bit set: the narrowphase updates it with its
    /// owner.
    pub fn mark_awake(&mut self, id: u32, awake: bool) {
        let stands_alone = self.contacts[id as usize].parent == NULL_LINK;
        mark_bit(&mut self.awake_bits, id, awake && stands_alone);
    }

    /// Files a contact in the awake list.
    pub fn awake_add(&mut self, id: u32) {
        self.mark_awake(id, true);
        let contact = &mut self.contacts[id as usize];
        contact.set = AWAKE_SET;
        contact.color = NULL_LINK;
        contact.local = self.awake_contacts.len() as u32;
        self.awake_contacts.push(id);
    }

    /// Files a contact in the disabled list, used when neither body is awake.
    pub fn disabled_add(&mut self, id: u32) {
        self.mark_awake(id, false);
        let contact = &mut self.contacts[id as usize];
        contact.set = DISABLED_SET;
        contact.color = NULL_LINK;
        contact.local = self.disabled_contacts.len() as u32;
        self.disabled_contacts.push(id);
    }

    /// Inserts a touching contact into the constraint graph and marks it awake.
    /// `body_count` is the number of rigid body slots, which sizes the colour
    /// bitsets.
    pub fn graph_add(&mut self, id: u32, body_count: usize) {
        let contact = &mut self.contacts[id as usize];
        self.graph.reserve_bodies(body_count);
        let b_static = contact.shape_b.is_static();
        let slot = self.graph.add(
            id,
            &graph::Bodies {
                a: contact.shape_a.rigid.index,
                b: if b_static {
                    0
                } else {
                    contact.shape_b.rigid.index
                },
                b_is_static: b_static,
            },
        );
        contact.color = slot.color;
        contact.local = slot.local;
        contact.set = AWAKE_SET;
        self.mark_awake(id, true);
    }

    /// Removes a contact from the constraint graph.
    pub fn graph_remove(&mut self, id: u32) {
        let contact = &mut self.contacts[id as usize];
        let b_static = contact.shape_b.is_static();
        let moved = self.graph.remove(
            &graph::Slot {
                color: contact.color,
                local: contact.local,
            },
            &graph::Bodies {
                a: contact.shape_a.rigid.index,
                b: if b_static {
                    0
                } else {
                    contact.shape_b.rigid.index
                },
                b_is_static: b_static,
            },
        );
        let local = contact.local;
        contact.color = NULL_LINK;
        contact.local = NULL_LINK;
        if moved != NULL_LINK {
            self.contacts[moved as usize].local = local;
        }
    }

    /// Creates a contact for a proxy pair and files it as awake or disabled.
    /// `shape_a` and `shape_b` are the shapes of the pair's proxies, and
    /// `awake` is whether either body is in the awake set. Returns the id of
    /// the new contact.
    pub fn create_contact<R: RigidEdgeLists + ?Sized>(
        &mut self,
        pair: &ProxyPair,
        shape_a: shape::Ref,
        shape_b: shape::Ref,
        awake: bool,
        rigid: &mut R,
    ) -> u32 {
        let id = match self.free_contacts.pop() {
            Some(id) => id,
            None => {
                self.contacts.push(Contact::default());
                (self.contacts.len() - 1) as u32
            }
        };
        self.contacts[id as usize] = Contact {
            alive: true,
            shape_a,
            shape_b,
            proxy_a: pair.a,
            proxy_b: pair.b,
            ..Contact::default()
        };
        self.contact_index.entry(pair.key).or_insert(id);
        self.add_edge(id, EdgeSide::A, rigid);
        self.add_edge(id, EdgeSide::B, rigid);
        if awake {
            self.awake_add(id);
        } else {
            self.disabled_add(id);
        }
        id
    }

    /// Creates a contact that the contact `parent` owns, for another contact
    /// normal of the same pair of shapes, and files it as awake or disabled.
    /// It is not in the pair index. Returns its id, which is also stored in
    /// the first free sibling slot of the parent.
    pub fn create_sibling<R: RigidEdgeLists + ?Sized>(
        &mut self,
        parent: u32,
        awake: bool,
        rigid: &mut R,
    ) -> u32 {
        let owner = self.contacts[parent as usize];
        let id = match self.free_contacts.pop() {
            Some(id) => id,
            None => {
                self.contacts.push(Contact::default());
                (self.contacts.len() - 1) as u32
            }
        };
        self.contacts[id as usize] = Contact {
            alive: true,
            shape_a: owner.shape_a,
            shape_b: owner.shape_b,
            proxy_a: owner.proxy_a,
            proxy_b: owner.proxy_b,
            parent,
            ..Contact::default()
        };
        let slot = self.contacts[parent as usize]
            .siblings
            .iter()
            .position(|&sibling| sibling == NULL_LINK)
            .expect("a contact owns at most one sibling per extra normal");
        self.contacts[parent as usize].siblings[slot] = id;
        self.add_edge(id, EdgeSide::A, rigid);
        self.add_edge(id, EdgeSide::B, rigid);
        if awake {
            self.awake_add(id);
        } else {
            self.disabled_add(id);
        }
        id
    }

    /// Destroys a contact and releases it from the pair index, both edge lists
    /// and whichever list holds it: the graph, the awake list, the disabled
    /// list, or the contact list of a sleeping set, which must then be passed
    /// as `sleeping_contacts`. The caller has already done the world-owned
    /// steps listed in the module documentation.
    pub fn destroy_contact<R: RigidEdgeLists + ?Sized>(
        &mut self,
        id: u32,
        rigid: &mut R,
        sleeping_contacts: Option<&mut Vec<u32>>,
    ) {
        let contact = self.contacts[id as usize];
        let key = pair_key(shape::Pair {
            a: contact.shape_a,
            b: contact.shape_b,
        });
        if self.contact_index.get(&key) == Some(&id) {
            self.contact_index.remove(&key);
        }
        if contact.parent != NULL_LINK {
            for sibling in &mut self.contacts[contact.parent as usize].siblings {
                if *sibling == id {
                    *sibling = NULL_LINK;
                }
            }
        }
        self.remove_edge(id, EdgeSide::A, rigid);
        self.remove_edge(id, EdgeSide::B, rigid);
        if contact.color != NULL_LINK {
            self.graph_remove(id);
        } else if contact.set == AWAKE_SET {
            list_remove(&mut self.awake_contacts, &mut self.contacts, id);
        } else if contact.set == DISABLED_SET {
            list_remove(&mut self.disabled_contacts, &mut self.contacts, id);
        } else if contact.set != NULL_LINK {
            let list = sleeping_contacts
                .expect("a contact in a sleeping set needs that set's contact list");
            list_remove(list, &mut self.contacts, id);
        }
        self.mark_awake(id, false);
        let contact = &mut self.contacts[id as usize];
        contact.alive = false;
        contact.set = NULL_LINK;
        self.free_contacts.push(id);
    }
}
