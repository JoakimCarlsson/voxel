//! Bookkeeping records of the physics world: per-body set and island links,
//! islands and sleeping sets.

use crate::body::RigidHandle;
use crate::contact;
use crate::contact::{NULL_LINK, RigidEdgeLists};

/// Per-slot bookkeeping linking a rigid body to its set, island and contact
/// edges.
#[derive(Clone, Debug)]
pub(crate) struct BodyRecord {
    /// Handle of the body that owns the slot.
    pub handle: RigidHandle,
    /// Awake set, sleeping set id or [`NULL_LINK`] when not simulated.
    pub set: u32,
    /// Position in the awake list or in the sleeping set body list.
    pub local: u32,
    /// Island the body belongs to.
    pub island: u32,
    /// Position in the island body list.
    pub island_local: u32,
    /// Contact edges, `(contact id << 1) | side`.
    pub edges: Vec<u32>,
    /// The joints of the body.
    pub joints: Vec<crate::joint::Handle>,
    /// Whether the slot holds a live body.
    pub alive: bool,
}

impl Default for BodyRecord {
    /// Returns an empty slot with every link null.
    fn default() -> Self {
        Self {
            handle: RigidHandle::default(),
            set: NULL_LINK,
            local: NULL_LINK,
            island: NULL_LINK,
            island_local: NULL_LINK,
            edges: Vec::new(),
            joints: Vec::new(),
            alive: false,
        }
    }
}

impl RigidEdgeLists for Vec<BodyRecord> {
    /// Returns the edge list of the record at a slot.
    fn rigid_edges_mut(&mut self, slot: u32) -> &mut Vec<u32> {
        &mut self[slot as usize].edges
    }
}

/// A touching contact recorded in an island with the slots of its two bodies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ContactLink {
    /// Contact id.
    pub contact: u32,
    /// Slot of the first body.
    pub body_a: u32,
    /// Slot of the second body, or [`NULL_LINK`] for a static shape.
    pub body_b: u32,
}

/// A group of awake or sleeping bodies connected by touching contacts.
#[derive(Clone, Debug)]
pub(crate) struct Island {
    /// Awake set or the id of the sleeping set that holds the island.
    pub set: u32,
    /// Position in the awake island list or the sleeping set island list.
    pub local: u32,
    /// Contacts removed since the island was last split.
    pub remove_count: u32,
    /// Slots of the bodies of the island.
    pub bodies: Vec<u32>,
    /// Touching contacts of the island.
    pub contacts: Vec<ContactLink>,
    /// Whether the slot holds a live island.
    pub alive: bool,
}

impl Default for Island {
    /// Returns an empty island slot with null links.
    fn default() -> Self {
        Self {
            set: NULL_LINK,
            local: NULL_LINK,
            remove_count: 0,
            bodies: Vec::new(),
            contacts: Vec::new(),
            alive: false,
        }
    }
}

/// Bodies, contacts and islands that fell asleep together.
#[derive(Clone, Debug, Default)]
pub(crate) struct SleepingSet {
    /// Slots of the sleeping bodies.
    pub bodies: Vec<u32>,
    /// Touching contacts held while asleep.
    pub contacts: Vec<u32>,
    /// Islands of the set.
    pub islands: Vec<u32>,
    /// Persisted events reported every step while the set sleeps.
    pub events: Vec<contact::Event>,
}
