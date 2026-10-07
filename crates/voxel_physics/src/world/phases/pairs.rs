//! Pair finding and the narrowphase: creating contacts for moved proxies,
//! updating the awake contacts and applying touching changes.
#![allow(
    unsafe_code,
    clippy::undocumented_unsafe_blocks,
    reason = "raw pointers into the shared body and contact arrays that the stage decomposition keeps disjoint"
)]

use crate::collision;
use crate::collision::voxel_narrow::{self, Clusters, Collider};
use crate::contact::events;
use crate::contact::recycle;
use crate::contact::refresh_manifold;
use crate::parallel::blocks;
use crate::parallel::shared;
use crate::shape;
use crate::shape::pair_key;
use crate::world;
use std::ops::Range;

use crate::collision::BroadPhase;
use crate::contact::{AWAKE_SET, Contact, NULL_LINK, ProxyPair, list_remove, mix_materials};

use crate::world::ShapeLookup;

/// Moved proxies per block when querying pairs.
const QUERY_GRAIN: usize = 64;

/// Awake contacts per block in the narrowphase.
const COLLIDE_GRAIN: usize = 128;

/// What the narrowphase found for one contact.
#[derive(Debug, Default)]
struct ContactOutcome {
    /// Whether the previous manifold was reused.
    recycled: bool,
    /// Encoded change, `(id << 1) | ended`, when the contact ended or its
    /// touching state differs from its island link.
    change: Option<u32>,
    /// The manifolds of a pair that involves a voxel shape, when they were
    /// rebuilt; the contacts that hold them are updated afterwards, in order.
    voxel: Option<Clusters>,
}

/// Collides a pair that involves a voxel shape: the manifold the contact holds
/// is reused when the shapes barely moved, and otherwise the manifolds, one for
/// each contact normal, are returned for the caller to distribute over the
/// contact and the contacts it owns.
fn collide_voxel_contact(
    shapes: &ShapeLookup,
    tolerances: &collision::Tolerances,
    recycling_enabled: bool,
    id: u32,
    contact: &mut Contact,
    scratch: &mut voxel_narrow::Scratch,
) -> ContactOutcome {
    let poses = recycle::Poses {
        a: shapes.pose_of(contact.shape_a),
        b: shapes.pose_of(contact.shape_b),
    };
    if recycling_enabled && recycle::try_reuse(contact, &poses, tolerances) {
        return ContactOutcome {
            recycled: true,
            change: (contact.touching != contact.linked).then_some(id << 1),
            voxel: None,
        };
    }
    let shape_a = shapes.shape_of(contact.shape_a);
    let shape_b = shapes.shape_of(contact.shape_b);
    let clusters = match (&shape_a.voxels, &shape_b.voxels) {
        (Some(first), Some(second)) => voxel_narrow::collide_voxels_with_scratch(
            (&poses.a, first),
            &Collider::Voxels(&poses.b, second),
            tolerances,
            &[],
            scratch,
        ),
        (Some(first), None) => voxel_narrow::collide_voxels_with_scratch(
            (&poses.a, first),
            &Collider::Box(&poses.b, &shape_b.material),
            tolerances,
            &[],
            scratch,
        ),
        (None, Some(second)) => voxel_narrow::collide_box_voxels_with_scratch(
            (&poses.a, &shape_a.material),
            (&poses.b, second),
            tolerances,
            &[],
            scratch,
        ),
        (None, None) => Clusters::default(),
    };
    ContactOutcome {
        recycled: false,
        change: None,
        voxel: Some(clusters),
    }
}

/// Updates one awake contact: ends it when its fat boxes no longer overlap,
/// and otherwise recycles or rebuilds its manifold and mixes its materials.
fn collide_contact(
    shapes: &ShapeLookup,
    broad_phase: &BroadPhase,
    tolerances: &collision::Tolerances,
    recycling_enabled: bool,
    id: u32,
    contact: &mut Contact,
    scratch: &mut voxel_narrow::Scratch,
) -> ContactOutcome {
    if contact.parent != NULL_LINK {
        return ContactOutcome::default();
    }
    if !broad_phase
        .fat_aabb(contact.proxy_a)
        .overlaps(broad_phase.fat_aabb(contact.proxy_b))
    {
        contact.touching = false;
        return ContactOutcome {
            recycled: false,
            change: Some((id << 1) | 1),
            voxel: None,
        };
    }
    if shapes.shape_of(contact.shape_a).voxels.is_some()
        || shapes.shape_of(contact.shape_b).voxels.is_some()
    {
        return collide_voxel_contact(shapes, tolerances, recycling_enabled, id, contact, scratch);
    }
    let poses = recycle::Poses {
        a: shapes.pose_of(contact.shape_a),
        b: shapes.pose_of(contact.shape_b),
    };
    let material_a = shapes.shape_of(contact.shape_a).material;
    let material_b = shapes.shape_of(contact.shape_b).material;
    let recycled = refresh_manifold(
        contact,
        &poses,
        (&material_a, &material_b),
        tolerances,
        recycling_enabled,
    );
    ContactOutcome {
        recycled,
        change: (contact.touching != contact.linked).then_some(id << 1),
        voxel: None,
    }
}

/// What the narrowphase reads, shared by all blocks.
struct CollideInputs<'a> {
    /// Shape and pose lookup.
    shapes: &'a ShapeLookup<'a>,
    /// Broadphase with the fat boxes.
    broad_phase: &'a BroadPhase,
    /// Collision tolerances.
    tolerances: &'a collision::Tolerances,
    /// Whether manifolds may be reused.
    recycling_enabled: bool,
}

/// What the narrowphase found for a block of contacts.
#[derive(Debug, Default)]
struct CollideBlock {
    /// Encoded changes, in contact order.
    changes: Vec<u32>,
    /// Contacts whose manifold was reused.
    recycled: u32,
    /// Contacts of voxel pairs that were reused and own other contacts.
    recycled_voxel: Vec<u32>,
    /// Manifolds rebuilt for the contacts of voxel pairs, in contact order.
    voxel: Vec<(u32, Clusters)>,
}

/// Updates the contacts of a block of ids.
///
/// Sound because the ids of the awake contacts are distinct and each block
/// holds its own ids, so no two blocks reach the same contact.
fn collide_block(
    inputs: &CollideInputs,
    contacts: &shared::Slice<Contact>,
    ids: &[u32],
    scratch: &mut voxel_narrow::Scratch,
) -> CollideBlock {
    let mut block = CollideBlock::default();
    for &id in ids {
        let contact = unsafe { contacts.get_mut(id as usize) };
        let outcome = collide_contact(
            inputs.shapes,
            inputs.broad_phase,
            inputs.tolerances,
            inputs.recycling_enabled,
            id,
            contact,
            scratch,
        );
        block.recycled += u32::from(outcome.recycled);
        block.changes.extend(outcome.change);
        if outcome.recycled && contact.siblings.iter().any(|&sibling| sibling != NULL_LINK) {
            block.recycled_voxel.push(id);
        }
        if let Some(clusters) = outcome.voxel {
            block.voxel.push((id, clusters));
        }
    }
    block
}

impl world::World {
    /// Finds the pairs of the moved proxies in a block that have no contact
    /// yet.
    fn find_new_pairs(&self, range: Range<usize>) -> Vec<ProxyPair> {
        let mut found = Vec::new();
        self.broad_phase
            .query_moved(range.start, range.end, |a, b| {
                let key = pair_key(shape::Pair {
                    a: *self.broad_phase.shape(a),
                    b: *self.broad_phase.shape(b),
                });
                if !self.contacts.contact_index.contains_key(&key) {
                    found.push(ProxyPair { a, b, key });
                }
            });
        found
    }

    /// Creates contacts for the new broadphase pairs of moved proxies and
    /// clears the move list. Blocks of moved proxies are queried
    /// independently, on the pool when there are at least two blocks of them, and their pairs are created in block order, skipping
    /// pairs another block already created.
    pub(crate) fn update_pairs(&mut self) {
        let moved = self.broad_phase.moved_count();
        let blocks = blocks::map(self.task_pool.as_ref(), moved, QUERY_GRAIN, |range| {
            self.find_new_pairs(range)
        });
        for block in blocks {
            for pair in block {
                if !self.contacts.contact_index.contains_key(&pair.key) {
                    self.create_contact(&pair);
                }
            }
        }
        self.broad_phase.clear_moves();
    }

    /// Lists the ids of the awake contacts in ascending order.
    fn awake_contact_ids(&self) -> Vec<u32> {
        let mut ids = Vec::new();
        for (word, &bits) in self.contacts.awake_bits.iter().enumerate() {
            let mut bits = bits;
            while bits != 0 {
                ids.push((word * 64) as u32 + bits.trailing_zeros());
                bits &= bits - 1;
            }
        }
        ids
    }

    /// Runs the narrowphase on the awake contacts and applies the touching
    /// changes it found. Blocks of contact ids are updated independently, on
    /// the pool when there are at least two blocks of them; their changes are
    /// concatenated and sorted by id before they are applied.
    pub(crate) fn collide(&mut self, stats: &mut world::Stats) {
        let tolerances = self.tolerances();
        let recycling_enabled = self.settings.contact_recycling_enabled;
        let ids = self.awake_contact_ids();
        self.changed_ids.clear();
        let shapes = ShapeLookup {
            rigid_bodies: &self.rigid_bodies,
            static_bodies: &self.static_bodies,
        };
        let broad_phase = &self.broad_phase;
        let contacts = shared::Slice::new(&mut self.contacts.contacts);
        self.collision_scratch.resize_with(
            ids.len().div_ceil(COLLIDE_GRAIN),
            voxel_narrow::Scratch::default,
        );
        let scratch = shared::Slice::new(&mut self.collision_scratch);
        let blocks = blocks::map(self.task_pool.as_ref(), ids.len(), COLLIDE_GRAIN, |range| {
            collide_block(
                &CollideInputs {
                    shapes: &shapes,
                    broad_phase,
                    tolerances: &tolerances,
                    recycling_enabled,
                },
                &contacts,
                &ids[range.clone()],
                unsafe { scratch.get_mut(range.start / COLLIDE_GRAIN) },
            )
        });
        for block in blocks {
            stats.recycled_contacts += block.recycled;
            self.changed_ids.extend(block.changes);
            for id in block.recycled_voxel {
                self.recycle_siblings(id, &tolerances);
            }
            for (id, clusters) in block.voxel {
                self.distribute_clusters(id, &clusters);
            }
        }
        self.changed_ids.sort_unstable();
        self.process_contact_changes();
    }

    /// Reuses the manifolds of the contacts a reused contact owns.
    fn recycle_siblings(&mut self, id: u32, tolerances: &collision::Tolerances) {
        let primary = self.contacts.contacts[id as usize];
        let shapes = ShapeLookup {
            rigid_bodies: &self.rigid_bodies,
            static_bodies: &self.static_bodies,
        };
        let poses = recycle::Poses {
            a: shapes.pose_of(primary.shape_a),
            b: shapes.pose_of(primary.shape_b),
        };
        for sibling in primary.siblings {
            if sibling == NULL_LINK {
                continue;
            }
            let contact = &mut self.contacts.contacts[sibling as usize];
            if contact.manifold.point_count == 0 {
                continue;
            }
            if !recycle::try_reuse(contact, &poses, tolerances) {
                contact.manifold.point_count = 0;
                contact.cache.valid = false;
                contact.touching = false;
            }
            if contact.touching != contact.linked {
                self.changed_ids.push(sibling << 1);
            }
        }
    }

    /// Hands the manifolds of a voxel pair to the contact of the pair and the
    /// contacts it owns. A manifold goes to the contact whose last normal it
    /// agrees with, so a contact keeps its accumulated impulses while its
    /// normal holds, and the others go to contacts that hold no points, which
    /// are created as needed. A contact left without a manifold stops
    /// touching.
    fn distribute_clusters(&mut self, id: u32, clusters: &Clusters) {
        let primary = self.contacts.contacts[id as usize];
        let shapes = ShapeLookup {
            rigid_bodies: &self.rigid_bodies,
            static_bodies: &self.static_bodies,
        };
        let poses = recycle::Poses {
            a: shapes.pose_of(primary.shape_a),
            b: shapes.pose_of(primary.shape_b),
        };
        let awake = self.bodies[primary.shape_a.rigid.index as usize].set == AWAKE_SET
            || (!primary.shape_b.is_static()
                && self.bodies[primary.shape_b.rigid.index as usize].set == AWAKE_SET);
        let mut slots = [id, NULL_LINK, NULL_LINK, NULL_LINK];
        slots[1..].copy_from_slice(&primary.siblings);
        let manifolds = &clusters.manifolds[..clusters.count];
        let mut chosen = [usize::MAX; voxel_narrow::MAX_CLUSTERS];
        let mut taken = [false; voxel_narrow::MAX_CLUSTERS];
        for (slot, &contact_id) in slots.iter().enumerate() {
            if contact_id == NULL_LINK {
                continue;
            }
            let old = self.contacts.contacts[contact_id as usize].manifold;
            if old.point_count == 0 {
                continue;
            }
            let best = manifolds
                .iter()
                .enumerate()
                .filter(|&(index, _)| !taken[index])
                .map(|(index, manifold)| (index, old.normal.dot(manifold.normal)))
                .filter(|&(_, dot)| dot > voxel_narrow::CONTINUITY_DOT)
                .max_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((index, _)) = best {
                taken[index] = true;
                chosen[slot] = index;
            }
        }
        let unmatched: Vec<usize> = (0..manifolds.len())
            .filter(|&index| !taken[index])
            .collect();
        for index in unmatched {
            let empty = |slot: usize| {
                slots[slot] == NULL_LINK
                    || self.contacts.contacts[slots[slot] as usize]
                        .manifold
                        .point_count
                        == 0
            };
            let free = |slot: usize| chosen[slot] == usize::MAX;
            let Some(slot) = (0..slots.len())
                .find(|&slot| free(slot) && empty(slot))
                .or_else(|| (0..slots.len()).find(|&slot| free(slot)))
            else {
                continue;
            };
            if slots[slot] == NULL_LINK {
                slots[slot] = self.contacts.create_sibling(id, awake, &mut self.bodies);
            }
            chosen[slot] = index;
        }
        for (slot, &contact_id) in slots.iter().enumerate() {
            if contact_id == NULL_LINK {
                continue;
            }
            let contact = &mut self.contacts.contacts[contact_id as usize];
            if chosen[slot] == usize::MAX {
                contact.manifold.point_count = 0;
                contact.cache.valid = false;
                contact.touching = false;
            } else {
                let index = chosen[slot];
                let previous = contact.manifold;
                contact.manifold = clusters.manifolds[index];
                voxel_narrow::carry_impulses(&previous, &mut contact.manifold);
                let (material_a, material_b) = clusters.materials[index];
                mix_materials(contact, &material_a, &material_b);
                recycle::cache_poses(contact, &poses);
                contact.touching = contact.manifold.point_count > 0;
            }
            if contact.touching != contact.linked {
                self.changed_ids.push(contact_id << 1);
            }
        }
    }

    /// Applies touching and ended transitions found by the narrowphase in
    /// contact id order.
    pub(crate) fn process_contact_changes(&mut self) {
        self.ended_events.clear();
        for position in 0..self.changed_ids.len() {
            let encoded = self.changed_ids[position];
            let id = encoded >> 1;
            let contact = self.contacts.contacts[id as usize];
            if !contact.alive {
                continue;
            }
            if encoded & 1 != 0 {
                if contact.linked {
                    self.ended_events.push(events::describe(&contact, false));
                }
                for sibling in contact.siblings {
                    if sibling != NULL_LINK {
                        let owned = self.contacts.contacts[sibling as usize];
                        if owned.linked {
                            self.ended_events.push(events::describe(&owned, false));
                        }
                    }
                }
                self.destroy_contact(id, false);
            } else if contact.touching && !contact.linked {
                self.link_contact(id);
                list_remove(
                    &mut self.contacts.awake_contacts,
                    &mut self.contacts.contacts,
                    id,
                );
                self.contacts.graph_add(id, self.bodies.len());
            } else if !contact.touching && contact.linked {
                self.ended_events.push(events::describe(&contact, false));
                self.contacts.contacts[id as usize].was_touching = false;
                self.unlink_contact(id);
                self.contacts.graph_remove(id);
                self.contacts.awake_add(id);
            }
        }
    }
}
