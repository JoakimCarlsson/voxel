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
use voxel_math::Vec3;

use crate::collision::BroadPhase;
use crate::contact::{
    AWAKE_SET, Contact, MAX_SIBLINGS, NULL_LINK, ProxyPair, list_remove, mix_materials,
};

use crate::world::ShapeLookup;

/// Moved proxies per block when querying pairs.
const QUERY_GRAIN: usize = 64;

/// Awake contacts a thread claims at a time in the narrowphase.
const COLLIDE_GRAIN: usize = 16;

/// Which manifold each contact of a pair that involves a voxel shape takes.
#[derive(Clone, Copy, Debug)]
struct ClusterPlan {
    /// The contact of the pair, then the contacts it owns or [`NULL_LINK`].
    slots: [u32; voxel_narrow::MAX_CLUSTERS],
    /// Index of the manifold each slot takes, or `usize::MAX` for none.
    chosen: [usize; voxel_narrow::MAX_CLUSTERS],
}

impl ClusterPlan {
    /// Tells whether a manifold goes to a contact that does not exist yet.
    fn needs_sibling(&self) -> bool {
        self.slots
            .iter()
            .zip(&self.chosen)
            .any(|(&slot, &chosen)| slot == NULL_LINK && chosen != usize::MAX)
    }
}

/// Decides which contact of a voxel pair takes which manifold. A manifold goes
/// to the contact whose last normal it agrees with, so a contact keeps its
/// accumulated impulses while its normal holds, and the others go to contacts
/// that hold no points, existing ones first. `manifold_of` returns the point
/// count and normal of the manifold a contact holds.
fn plan_clusters(
    id: u32,
    siblings: [u32; MAX_SIBLINGS],
    clusters: &Clusters,
    manifold_of: impl Fn(u32) -> (u32, Vec3),
) -> ClusterPlan {
    let mut slots = [id, NULL_LINK, NULL_LINK, NULL_LINK];
    slots[1..].copy_from_slice(&siblings);
    let manifolds = &clusters.manifolds[..clusters.count];
    let mut chosen = [usize::MAX; voxel_narrow::MAX_CLUSTERS];
    let mut taken = [false; voxel_narrow::MAX_CLUSTERS];
    let mut empty = [true; voxel_narrow::MAX_CLUSTERS];
    for (slot, &contact_id) in slots.iter().enumerate() {
        if contact_id == NULL_LINK {
            continue;
        }
        let (point_count, normal) = manifold_of(contact_id);
        if point_count == 0 {
            continue;
        }
        empty[slot] = false;
        let best = manifolds
            .iter()
            .enumerate()
            .filter(|&(index, _)| !taken[index])
            .map(|(index, manifold)| (index, normal.dot(manifold.normal)))
            .filter(|&(_, dot)| dot > voxel_narrow::CONTINUITY_DOT)
            .max_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((index, _)) = best {
            taken[index] = true;
            chosen[slot] = index;
        }
    }
    for (index, _) in taken
        .iter()
        .enumerate()
        .take(manifolds.len())
        .filter(|(_, taken)| !**taken)
    {
        let free = |slot: usize| chosen[slot] == usize::MAX;
        let Some(slot) = (0..slots.len())
            .find(|&slot| free(slot) && empty[slot])
            .or_else(|| (0..slots.len()).find(|&slot| free(slot)))
        else {
            continue;
        };
        chosen[slot] = index;
    }
    ClusterPlan { slots, chosen }
}

/// Gives a contact of a voxel pair the manifold with an index in `clusters`,
/// carrying its accumulated impulses over, or takes its points away for
/// `usize::MAX`. Returns whether its touching state now differs from its
/// island link.
fn assign_cluster(
    contact: &mut Contact,
    clusters: &Clusters,
    index: usize,
    poses: &recycle::Poses,
) -> bool {
    if index == usize::MAX {
        contact.manifold.point_count = 0;
        contact.cache.valid = false;
        contact.touching = false;
    } else {
        let previous = contact.manifold;
        contact.manifold = clusters.manifolds[index];
        voxel_narrow::carry_impulses(&previous, &mut contact.manifold);
        let (material_a, material_b) = clusters.materials[index];
        mix_materials(contact, &material_a, &material_b);
        recycle::cache_poses(contact, poses);
        contact.touching = contact.manifold.point_count > 0;
    }
    contact.touching != contact.linked
}

/// Reuses the manifold of a contact whose owner was reused, or takes its
/// points away when it cannot be. Returns whether its touching state now
/// differs from its island link.
fn recycle_sibling(
    contact: &mut Contact,
    poses: &recycle::Poses,
    tolerances: &collision::Tolerances,
) -> bool {
    if contact.manifold.point_count == 0 {
        return false;
    }
    if !recycle::try_reuse(contact, poses, tolerances) {
        contact.manifold.point_count = 0;
        contact.cache.valid = false;
        contact.touching = false;
    }
    contact.touching != contact.linked
}

/// Scans the cells of a pair that involves a voxel shape and returns its
/// manifolds, one for each contact normal.
fn scan_voxel_pair(
    shapes: &ShapeLookup,
    tolerances: &collision::Tolerances,
    contact: &Contact,
    poses: &recycle::Poses,
    scratch: &mut voxel_narrow::Scratch,
) -> Clusters {
    let shape_a = shapes.shape_of(contact.shape_a);
    let shape_b = shapes.shape_of(contact.shape_b);
    match (&shape_a.voxels, &shape_b.voxels) {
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
    }
}

/// Collides a pair that involves a voxel shape, with the contacts the contact
/// of the pair owns.
///
/// The manifolds are reused when the shapes barely moved. A pair that holds no
/// points and whose bounding boxes are apart, along the axis that parted them
/// last time or any other, is left as it is. Otherwise the cells are scanned
/// and the manifolds, one for each contact normal, are handed to the contacts;
/// when that takes a contact that does not exist yet, the manifolds are kept
/// by the worker for the caller to distribute in contact order.
///
/// Sound because the awake ids hold no owned contact, so only the thread that
/// holds the owner reaches the contacts it owns.
fn collide_voxel_contact(
    inputs: &CollideInputs,
    contacts: &shared::Slice<Contact>,
    id: u32,
    contact: &mut Contact,
    worker: &mut CollideWorker,
) {
    let tolerances = inputs.tolerances;
    let poses = recycle::Poses {
        a: inputs.shapes.pose_of(contact.shape_a),
        b: inputs.shapes.pose_of(contact.shape_b),
    };
    if inputs.recycling_enabled && recycle::try_reuse(contact, &poses, tolerances) {
        worker.recycled += 1;
        if contact.touching != contact.linked {
            worker.changes.push(id << 1);
        }
        for sibling in contact.siblings {
            if sibling != NULL_LINK
                && recycle_sibling(
                    unsafe { contacts.get_mut(sibling as usize) },
                    &poses,
                    tolerances,
                )
            {
                worker.changes.push(sibling << 1);
            }
        }
        return;
    }
    let apart = collision::boxes_apart(
        &poses.a,
        &poses.b,
        contact.manifold.separating_axis,
        tolerances,
    );
    let idle = contact.manifold.point_count == 0
        && contact.siblings.iter().all(|&sibling| {
            sibling == NULL_LINK
                || unsafe { contacts.get(sibling as usize) }
                    .manifold
                    .point_count
                    == 0
        });
    if let Some(axis) = apart
        && idle
    {
        contact.manifold.separating_axis = axis;
        if contact.touching != contact.linked {
            worker.changes.push(id << 1);
        }
        return;
    }
    let clusters = match apart {
        Some(_) => Clusters::default(),
        None => scan_voxel_pair(
            inputs.shapes,
            tolerances,
            contact,
            &poses,
            &mut worker.scratch,
        ),
    };
    let plan = plan_clusters(id, contact.siblings, &clusters, |contact_id| {
        if contact_id == id {
            (contact.manifold.point_count, contact.manifold.normal)
        } else {
            let owned = unsafe { contacts.get(contact_id as usize) };
            (owned.manifold.point_count, owned.manifold.normal)
        }
    });
    if plan.needs_sibling() {
        worker.deferred.push((id, clusters));
        return;
    }
    if assign_cluster(contact, &clusters, plan.chosen[0], &poses) {
        worker.changes.push(id << 1);
    }
    for slot in 1..plan.slots.len() {
        let sibling = plan.slots[slot];
        if sibling != NULL_LINK
            && assign_cluster(
                unsafe { contacts.get_mut(sibling as usize) },
                &clusters,
                plan.chosen[slot],
                &poses,
            )
        {
            worker.changes.push(sibling << 1);
        }
    }
    if let Some(axis) = apart {
        contact.manifold.separating_axis = axis;
    }
}

/// Updates one awake contact: ends it when its fat boxes no longer overlap,
/// and otherwise recycles or rebuilds its manifold and mixes its materials.
fn collide_contact(
    inputs: &CollideInputs,
    contacts: &shared::Slice<Contact>,
    id: u32,
    contact: &mut Contact,
    worker: &mut CollideWorker,
) {
    let shapes = inputs.shapes;
    if contact.parent != NULL_LINK {
        return;
    }
    if !inputs
        .broad_phase
        .fat_aabb(contact.proxy_a)
        .overlaps(inputs.broad_phase.fat_aabb(contact.proxy_b))
    {
        contact.touching = false;
        worker.changes.push((id << 1) | 1);
        return;
    }
    if shapes.shape_of(contact.shape_a).voxels.is_some()
        || shapes.shape_of(contact.shape_b).voxels.is_some()
    {
        collide_voxel_contact(inputs, contacts, id, contact, worker);
        return;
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
        inputs.tolerances,
        inputs.recycling_enabled,
    );
    worker.recycled += u32::from(recycled);
    if contact.touching != contact.linked {
        worker.changes.push(id << 1);
    }
}

/// What the narrowphase reads, shared by all threads.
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

/// The buffers of one thread of the narrowphase and what it found, kept
/// between steps so that a step allocates nothing once they have grown.
#[derive(Debug, Default)]
pub(crate) struct CollideWorker {
    /// Reusable voxel candidate buffers.
    scratch: voxel_narrow::Scratch,
    /// Encoded changes, `(id << 1) | ended`, of the contacts that ended or
    /// whose touching state differs from their island link.
    changes: Vec<u32>,
    /// Contacts whose manifold was reused.
    recycled: u32,
    /// Manifolds of the voxel pairs that need another contact created before
    /// they can be handed out.
    deferred: Vec<(u32, Clusters)>,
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

    /// Lists the ids of the awake contacts in ascending order into `ids`.
    fn awake_contact_ids(&self, ids: &mut Vec<u32>) {
        ids.clear();
        for (word, &bits) in self.contacts.awake_bits.iter().enumerate() {
            let mut bits = bits;
            while bits != 0 {
                ids.push((word * 64) as u32 + bits.trailing_zeros());
                bits &= bits - 1;
            }
        }
    }

    /// Runs the narrowphase on the awake contacts and applies the touching
    /// changes it found.
    ///
    /// Threads claim small blocks of contact ids as they go, so a few pairs
    /// that cost far more than the rest do not hold one thread back. A contact
    /// is updated from its own state alone, so the outcome does not depend on
    /// which thread took it: the changes are sorted by id before they are
    /// applied, and the manifolds that need a new contact are handed out in
    /// id order.
    ///
    /// Sound because the ids of the awake contacts are distinct, each is
    /// claimed by one thread, and each thread has its own worker.
    pub(crate) fn collide(&mut self, stats: &mut world::Stats) {
        let tolerances = self.tolerances();
        let recycling_enabled = self.settings.contact_recycling_enabled;
        let mut ids = std::mem::take(&mut self.collide_ids);
        self.awake_contact_ids(&mut ids);
        self.changed_ids.clear();
        let mut workers = std::mem::take(&mut self.collide_workers);
        let shapes = ShapeLookup {
            rigid_bodies: &self.rigid_bodies,
            static_bodies: &self.static_bodies,
        };
        let inputs = CollideInputs {
            shapes: &shapes,
            broad_phase: &self.broad_phase,
            tolerances: &tolerances,
            recycling_enabled,
        };
        let contacts = shared::Slice::new(&mut self.contacts.contacts);
        blocks::run_with_state(
            self.task_pool.as_ref(),
            ids.len(),
            COLLIDE_GRAIN,
            &mut workers,
            |worker: &mut CollideWorker, range| {
                for &id in &ids[range] {
                    let contact = unsafe { contacts.get_mut(id as usize) };
                    collide_contact(&inputs, &contacts, id, contact, worker);
                }
            },
        );
        let mut deferred = std::mem::take(&mut self.collide_deferred);
        for worker in &mut workers {
            stats.recycled_contacts += worker.recycled;
            worker.recycled = 0;
            self.changed_ids.append(&mut worker.changes);
            deferred.append(&mut worker.deferred);
        }
        deferred.sort_unstable_by_key(|&(id, _)| id);
        for (id, clusters) in deferred.drain(..) {
            self.distribute_clusters(id, &clusters);
        }
        self.collide_deferred = deferred;
        self.collide_workers = workers;
        self.collide_ids = ids;
        self.changed_ids.sort_unstable();
        self.process_contact_changes();
    }

    /// Hands the manifolds of a voxel pair to the contact of the pair and the
    /// contacts it owns, creating the contacts the plan of the manifolds
    /// calls for. A contact left without a manifold stops touching.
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
        let mut plan = plan_clusters(id, primary.siblings, clusters, |contact_id| {
            let manifold = &self.contacts.contacts[contact_id as usize].manifold;
            (manifold.point_count, manifold.normal)
        });
        for slot in 0..plan.slots.len() {
            if plan.slots[slot] == NULL_LINK {
                if plan.chosen[slot] == usize::MAX {
                    continue;
                }
                plan.slots[slot] = self.contacts.create_sibling(id, awake, &mut self.bodies);
            }
            let contact_id = plan.slots[slot];
            let contact = &mut self.contacts.contacts[contact_id as usize];
            if assign_cluster(contact, clusters, plan.chosen[slot], &poses) {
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
