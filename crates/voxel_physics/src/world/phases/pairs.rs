//! Pair finding and the narrowphase: creating contacts for moved proxies,
//! updating the awake contacts and applying touching changes.
#![allow(
    unsafe_code,
    clippy::undocumented_unsafe_blocks,
    reason = "raw pointers into the shared body and contact arrays that the stage decomposition keeps disjoint"
)]

use crate::collision;
use crate::collision::voxel_narrow::{self, Clusters, Collider, Lookahead};
use crate::contact::events;
use crate::contact::recycle;
use crate::contact::refresh_manifold;
use crate::parallel::blocks;
use crate::parallel::shared;
use crate::shape;
use crate::shape::pair_key;
use crate::world;
use crate::world::phases::continuous;
use std::ops::Range;
use voxel_math::{Aabb, Vec3};
use voxel_tasks::Pool;

use crate::collision::BroadPhase;
use crate::contact::{
    AWAKE_SET, Contact, MAX_SIBLINGS, NULL_LINK, ProxyPair, list_remove, mix_materials,
};

use crate::world::ShapeLookup;

/// Moved proxies per block when querying pairs.
const QUERY_GRAIN: usize = 64;

/// Awake contacts a thread claims at a time in the narrowphase.
const COLLIDE_GRAIN: usize = 16;

/// Awake bodies per block when their expected motions are read.
const MOTION_GRAIN: usize = 512;

/// Fraction of the finer feature of a pair, a cell or the thinnest side of a
/// box, that the pair must close in a step before the narrowphase looks ahead
/// to where the shapes meet; slower pairs sink in less than the cell
/// separating axes can resolve.
const LOOK_AHEAD_FRACTION: f32 = 0.5;

/// Most finest features of a pair the narrowphase reaches beyond the
/// speculative distance for a fast pair, which bounds the cells it scans.
const MAX_REACH_FEATURES: f32 = 6.0;

/// How a pair that involves a voxel shape closes during the coming step.
#[derive(Clone, Copy, Debug)]
enum Approach {
    /// The narrowphase runs at the poses of the shapes.
    Near(Reach),
    /// The shapes meet after the first shape moves by `lead` relative to the
    /// second: the narrowphase runs there and its points are moved back as
    /// speculative points.
    Ahead {
        /// Relative motion of the first shape to where the shapes meet.
        lead: Vec3,
        /// How far the narrowphase looks there.
        reach: Reach,
    },
    /// The shapes do not meet during the step.
    Clear,
}

/// How far beyond the speculative distance the narrowphase of a pair looks.
#[derive(Clone, Copy, Debug)]
struct Reach {
    /// Relative travel of the first shape in the step.
    travel: Vec3,
    /// Relative travel left where the narrowphase runs.
    rest: Vec3,
    /// Most extra speculative distance.
    most: f32,
    /// Least closing along a normal that is worth looking further for.
    least: f32,
    /// How far a point of either shape can move by its body turning in the
    /// step, which points may close by beyond the travel.
    spread: f32,
}

/// Returns the edge of the finest feature of a shape: its cell, or twice its
/// smallest half extent.
fn finest_feature(shape: &shape::Cuboid) -> f32 {
    match &shape.voxels {
        Some(voxels) => voxels.size(),
        None => {
            2.0 * shape
                .half_extents
                .x
                .min(shape.half_extents.y)
                .min(shape.half_extents.z)
        }
    }
}

/// Finds how a pair closes during the coming step. A pair whose relative
/// travel exceeds both the speculative distance and a quarter of its finest
/// feature, `least`, may need more than the speculative distance: a pair
/// that touched last step is looked at where it is, and any other pair of
/// two rigid bodies is swept to where its shapes meet and looked at there.
/// The narrowphase then looks further along the normals it finds by as much
/// as the travel left closes along them, up to a few features: a fast thin
/// shape is so stopped by speculative points instead of passing through the
/// other within one step. A rigid body that has yet to reach a static one is
/// left to the continuous phase, which moves it back to where they meet.
fn approach(inputs: &CollideInputs, contact: &Contact, poses: &recycle::Poses) -> Approach {
    let shapes = inputs.shapes;
    let travel = inputs.travel_of(contact.shape_a) - inputs.travel_of(contact.shape_b);
    let shape_a = shapes.shape_of(contact.shape_a);
    let shape_b = shapes.shape_of(contact.shape_b);
    let speculative = inputs.tolerances.speculative_distance;
    let feature = finest_feature(shape_a).min(finest_feature(shape_b));
    let least = (LOOK_AHEAD_FRACTION * feature).max(speculative);
    let reach = Reach {
        travel,
        rest: travel,
        most: MAX_REACH_FEATURES * feature,
        least,
        spread: inputs.arc_of(contact.shape_a) + inputs.arc_of(contact.shape_b),
    };
    let distance = travel.length();
    if distance + reach.spread <= least {
        return Approach::Near(Reach { most: 0.0, ..reach });
    }
    if contact.manifold.point_count > 0 {
        return Approach::Near(reach);
    }
    if contact.shape_a.is_static() || contact.shape_b.is_static() {
        return Approach::Near(Reach { most: 0.0, ..reach });
    }
    let bounds_a = collision::box_aabb(&poses.a);
    let swept = bounds_a.merge(&Aabb::new(bounds_a.min + travel, bounds_a.max + travel));
    if !swept.overlaps(&collision::box_aabb(&poses.b).grow(speculative + reach.spread)) {
        return Approach::Clear;
    }
    if collision::boxes_swept_apart(
        &poses.a,
        &poses.b,
        (travel, contact.manifold.separating_axis),
        speculative + reach.spread,
    ) {
        return Approach::Clear;
    }
    let fraction = match continuous::time_of_contact(
        (shape_a, &poses.a),
        travel,
        (shape_b, &poses.b),
        inputs.tolerances,
    ) {
        None => return Approach::Clear,
        Some(fraction) => fraction,
    };
    let lead = travel * fraction;
    if lead.dot(lead) <= speculative * speculative {
        Approach::Near(reach)
    } else {
        Approach::Ahead {
            lead,
            reach: Reach {
                rest: travel - lead,
                ..reach
            },
        }
    }
}

/// Scans a pair with its shapes at `poses` within the speculative distance,
/// and once more as far beyond it as the travel left closes along the
/// normals found, up to the most of `reach`, when that is at least its
/// least. The second scan looks along the travel left only. `known` is how
/// far the travel left closes along the normals the pair had last step:
/// when that already reaches the least, the pair is scanned once, that far.
fn scan_reaching(
    inputs: &CollideInputs,
    contact: &Contact,
    poses: &recycle::Poses,
    (reach, known): (&Reach, f32),
    worker: &mut CollideWorker,
) -> Clusters {
    let known = known.min(reach.most);
    let closing = if known >= reach.least {
        known
    } else {
        let clusters = scan_voxel_pair(
            inputs.shapes,
            inputs.tolerances,
            contact,
            poses,
            &mut worker.scratch,
            (
                inputs.pool,
                &Lookahead {
                    heading: static_heading(contact, reach),
                    checked: true,
                    fixed: contact.shape_a.is_static() || contact.shape_b.is_static(),
                    ..Lookahead::default()
                },
            ),
        );
        let closing = clusters.manifolds[..clusters.count]
            .iter()
            .map(|manifold| reach.rest.dot(manifold.normal))
            .fold(0.0, f32::max)
            .min(reach.most);
        if closing < reach.least {
            return clusters;
        }
        closing
    };
    scan_voxel_pair(
        inputs.shapes,
        inputs.tolerances,
        contact,
        poses,
        &mut worker.scratch,
        (
            inputs.pool,
            &Lookahead {
                sweep: reach.rest,
                reach: closing,
                heading: static_heading(contact, reach),
                checked: true,
                fixed: contact.shape_a.is_static() || contact.shape_b.is_static(),
            },
        ),
    )
}

/// Returns the relative travel of a pair that involves a static shape, which
/// parts shapes that sank deep into each other back the way the rigid one
/// came, and nothing for two rigid bodies, which are parted along their
/// shallowest axis.
fn static_heading(contact: &Contact, reach: &Reach) -> Vec3 {
    if contact.shape_a.is_static() || contact.shape_b.is_static() {
        reach.travel
    } else {
        Vec3::ZERO
    }
}

/// Returns tolerances whose speculative distance reaches `reach` further.
fn widened(tolerances: &collision::Tolerances, reach: f32) -> collision::Tolerances {
    collision::Tolerances {
        speculative_distance: tolerances.speculative_distance + reach,
        ..*tolerances
    }
}

/// Moves the manifolds found with the first shape moved ahead by `lead` back
/// to where the shapes are: each point moves back by half the lead, the
/// middle between the surfaces, and its separation grows by the part of the
/// lead along the normal.
fn move_back(clusters: &mut Clusters, lead: Vec3) {
    let half = lead * 0.5;
    for manifold in &mut clusters.manifolds[..clusters.count] {
        let closing = lead.dot(manifold.normal);
        for point in &mut manifold.points[..manifold.point_count as usize] {
            point.point -= half;
            point.separation += closing;
        }
    }
}

/// Drops the manifolds a pair cannot close during the step: those whose
/// nearest point lies farther apart than the speculative distance plus the
/// part of the relative `travel` of the first shape along their normal. A
/// manifold beside a shape that slides past the other is dropped this way,
/// and only those ahead of it are kept. A kept manifold keeps all its points,
/// so that the far side of a shape that strikes at an edge and turns stays
/// held. `speculative` includes how far the bodies can turn the points
/// closer.
fn keep_reachable(clusters: &mut Clusters, travel: Vec3, speculative: f32) {
    let mut kept = 0;
    for index in 0..clusters.count {
        let manifold = clusters.manifolds[index];
        let limit = speculative + travel.dot(manifold.normal).max(0.0);
        let nearest = manifold.points[..manifold.point_count as usize]
            .iter()
            .map(|point| point.separation)
            .fold(f32::MAX, f32::min);
        if nearest <= limit {
            clusters.manifolds[kept] = manifold;
            clusters.materials[kept] = clusters.materials[index];
            kept += 1;
        }
    }
    clusters.count = kept;
}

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
/// manifolds, one for each contact normal; the scan runs on `pool` when one
/// is given and looks ahead as `look` asks.
fn scan_voxel_pair(
    shapes: &ShapeLookup,
    tolerances: &collision::Tolerances,
    contact: &Contact,
    poses: &recycle::Poses,
    scratch: &mut voxel_narrow::Scratch,
    scan: (Option<&Pool>, &Lookahead),
) -> Clusters {
    let shape_a = shapes.shape_of(contact.shape_a);
    let shape_b = shapes.shape_of(contact.shape_b);
    match (&shape_a.voxels, &shape_b.voxels) {
        (Some(first), Some(second)) => voxel_narrow::collide_voxel_pair_with_scratch(
            (&poses.a, first),
            (&poses.b, second),
            tolerances,
            scratch,
            scan,
        ),
        (Some(first), None) => voxel_narrow::collide_voxels_with_scratch(
            (&poses.a, first),
            &Collider::Box(&poses.b, &shape_b.material),
            tolerances,
            &[],
            scratch,
            scan,
        ),
        (None, Some(second)) => voxel_narrow::collide_box_voxels_with_scratch(
            (&poses.a, &shape_a.material),
            (&poses.b, second),
            tolerances,
            &[],
            scratch,
            scan,
        ),
        (None, None) => Clusters::default(),
    }
}

/// Returns how far the travel left of a pair closes along the normals its
/// contact and siblings had last step, at most: zero when none had points.
///
/// Sound because the siblings of a contact are owned by it, and only the
/// thread that holds the owner reaches them.
fn known_closing(contact: &Contact, contacts: &shared::Slice<Contact>, reach: &Reach) -> f32 {
    std::iter::once(contact.manifold)
        .chain(
            contact
                .siblings
                .iter()
                .filter(|&&sibling| sibling != NULL_LINK)
                .map(|&sibling| unsafe { contacts.get(sibling as usize) }.manifold),
        )
        .filter(|manifold| manifold.point_count > 0)
        .map(|manifold| reach.rest.dot(manifold.normal))
        .fold(0.0, f32::max)
}

/// Collides a pair that involves a voxel shape, with the contacts the contact
/// of the pair owns.
///
/// The manifolds are reused when the shapes barely moved and the step cannot
/// close them by more than the speculative distance. A pair that holds no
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
    let approach = approach(inputs, contact, &poses);
    let slow = match &approach {
        Approach::Near(reach) => {
            reach.most == 0.0 || known_closing(contact, contacts, reach) < reach.least
        }
        _ => false,
    };
    if inputs.recycling_enabled && slow && recycle::try_reuse(contact, &poses, tolerances) {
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
    let apart = match approach {
        Approach::Near(_) if contact.manifold.point_count > 0 => None,
        Approach::Near(reach) => collision::boxes_apart(
            &poses.a,
            &poses.b,
            contact.manifold.separating_axis,
            &widened(
                tolerances,
                if reach.most > 0.0 {
                    reach.travel.length() + reach.spread
                } else {
                    0.0
                },
            ),
        ),
        Approach::Ahead { .. } => None,
        Approach::Clear => Some(contact.manifold.separating_axis),
    };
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
    let clusters = match (apart, approach) {
        (Some(_), _) | (None, Approach::Clear) => Clusters::default(),
        (None, Approach::Ahead { lead, reach }) => {
            let mut ahead = poses;
            ahead.a.center += lead;
            let rest = reach.rest.length();
            let mut clusters = scan_reaching(inputs, contact, &ahead, (&reach, rest), worker);
            move_back(&mut clusters, lead);
            keep_reachable(
                &mut clusters,
                reach.travel,
                tolerances.speculative_distance + reach.spread,
            );
            clusters
        }
        (None, Approach::Near(reach)) => {
            let known = known_closing(contact, contacts, &reach);
            let mut clusters = scan_reaching(inputs, contact, &poses, (&reach, known), worker);
            keep_reachable(
                &mut clusters,
                reach.travel,
                tolerances.speculative_distance + reach.spread,
            );
            clusters
        }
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
        let cells = if inputs.defer_large {
            overlap_cells(inputs, contact)
        } else {
            0.0
        };
        if cells > LARGE_PAIR_CELLS {
            worker.large.push((cells.min(u32::MAX as f32) as u32, id));
            return;
        }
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

/// Cells of the overlap of the fat boxes of a voxel pair, of the finer
/// grid, above which the pair is set aside and scanned after the others.
const LARGE_PAIR_CELLS: f32 = 4096.0;

/// Threads for each of the largest pairs that are scanned one after the
/// other, each with its rows split over the threads; the other large pairs
/// are handed out one to a thread.
const LARGE_PAIRS_PER_THREAD: usize = 4;

/// How many cells of its finer grid the fat boxes of a pair that involves a
/// voxel shape overlap by. Over [`LARGE_PAIR_CELLS`] they are too many for
/// one thread to scan while the others wait.
fn overlap_cells(inputs: &CollideInputs, contact: &Contact) -> f32 {
    let a = inputs.broad_phase.fat_aabb(contact.proxy_a);
    let b = inputs.broad_phase.fat_aabb(contact.proxy_b);
    let extent = (a.max.min(b.max) - a.min.max(b.min)).max(Vec3::ZERO);
    let cell = [contact.shape_a, contact.shape_b]
        .iter()
        .filter_map(|&shape| inputs.shapes.shape_of(shape).voxels.as_ref())
        .map(|voxels| voxels.size())
        .fold(f32::MAX, f32::min);
    extent.x * extent.y * extent.z / (cell * cell * cell)
}

/// What the narrowphase reads, shared by all threads.
struct CollideInputs<'a> {
    /// Shape and pose lookup.
    shapes: &'a ShapeLookup<'a>,
    /// Broadphase with the fat boxes.
    broad_phase: &'a BroadPhase,
    /// Collision tolerances.
    tolerances: &'a collision::Tolerances,
    /// Gravity of the step.
    gravity: Vec3,
    /// Length of the step in seconds.
    dt: f32,
    /// Whether manifolds may be reused.
    recycling_enabled: bool,
    /// The pool the rows of cells of a large pair are split over.
    pool: Option<&'a Pool>,
    /// Whether a large voxel pair is set aside in the worker instead of
    /// being scanned.
    defer_large: bool,
    /// How each rigid body slot moves in the step, as
    /// [`world::World::fill_body_motions`] found it.
    motions: &'a [(Vec3, f32)],
}

impl CollideInputs<'_> {
    /// Returns how far the body of a shape is expected to move in the step;
    /// a static body moves at its kinematic velocity.
    fn travel_of(&self, reference: shape::Ref) -> Vec3 {
        if reference.is_static() {
            self.shapes.travel_of(reference, self.gravity, self.dt)
        } else {
            self.motions[reference.rigid.index as usize].0
        }
    }

    /// Returns how far a point of a shape can move in the step by its body
    /// turning: the angular speed of the body times the step times the
    /// diagonal of the shape.
    fn arc_of(&self, reference: shape::Ref) -> f32 {
        if reference.is_static() {
            self.shapes.arc_of(reference, self.dt)
        } else {
            let half = self.shapes.shape_of(reference).half_extents;
            self.motions[reference.rigid.index as usize].1 * (2.0 * half.length())
        }
    }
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
    /// The large voxel pairs set aside for a pass of their own, each the
    /// cells its fat boxes overlap by and the id of its contact.
    large: Vec<(u32, u32)>,
}

impl world::World {
    /// Fills the expected motion of every rigid body slot for the coming
    /// step: the travel and angular speed times the step of each awake body,
    /// and nothing for the others, which do not move. A pair reads the two
    /// entries of its bodies instead of the bodies themselves. The awake
    /// bodies are read in blocks, on the pool when there are at least two.
    ///
    /// Sound because the awake slots are distinct, so no two blocks write
    /// the same entry.
    fn fill_body_motions(&mut self) {
        let dt = self.settings.fixed_step_seconds;
        let gravity = self.settings.gravity;
        self.body_motions.clear();
        self.body_motions
            .resize(self.bodies.len(), (Vec3::ZERO, 0.0));
        let motions = shared::Slice::new(&mut self.body_motions);
        let (awake, records, bodies) = (&self.awake_bodies, &self.bodies, &self.rigid_bodies);
        let pool = world::step_pool(&self.task_pool, awake.len(), self.busy);
        blocks::run_split(pool, awake.len(), MOTION_GRAIN, |range| {
            for &slot in &awake[range] {
                let body = bodies.at(records[slot as usize].handle);
                let motion = (
                    world::resolve::rigid_travel(body, gravity, dt),
                    body.angular_velocity().length() * dt,
                );
                unsafe { *motions.get_mut(slot as usize) = motion };
            }
        });
    }
}

impl world::World {
    /// Finds the pairs of the moved proxies in a block that have no contact
    /// yet and whose bodies no joint keeps from colliding.
    fn find_new_pairs(&self, range: Range<usize>) -> Vec<ProxyPair> {
        let mut found = Vec::new();
        self.broad_phase
            .query_moved(range.start, range.end, |a, b| {
                let (shape_a, shape_b) = (*self.broad_phase.shape(a), *self.broad_phase.shape(b));
                let key = pair_key(shape::Pair {
                    a: shape_a,
                    b: shape_b,
                });
                if !self.contacts.contact_index.contains_key(&key)
                    && !self.joined_apart(&shape_a, &shape_b)
                {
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
        let blocks = blocks::map(self.pool(), moved, QUERY_GRAIN, |range| {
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
    /// A voxel pair whose bounds overlap by many cells costs far more than the
    /// rest. The threads claim the pairs in small blocks as they go and set
    /// such a pair aside when they meet one. The pairs set aside are then
    /// scanned largest first: the largest few, one for every four threads,
    /// one after the other with the rows of cells of each split over the
    /// threads, so that no thread is left to scan a wall against a building
    /// alone while the others wait, and the rest handed out one to a thread.
    /// A contact is updated from its own state alone, so the outcome does
    /// not depend on which thread took it or when: the changes are sorted by
    /// id before they are applied, and the manifolds that need a new contact
    /// are handed out in id order.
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
        self.fill_body_motions();
        let shapes = ShapeLookup {
            rigid_bodies: &self.rigid_bodies,
            static_bodies: &self.static_bodies,
        };
        let pool = world::step_pool(&self.task_pool, self.awake_bodies.len(), self.busy);
        let inputs = CollideInputs {
            shapes: &shapes,
            broad_phase: &self.broad_phase,
            tolerances: &tolerances,
            recycling_enabled,
            gravity: self.settings.gravity,
            dt: self.settings.fixed_step_seconds,
            motions: &self.body_motions,
            pool: None,
            defer_large: pool.is_some(),
        };
        let contacts = shared::Slice::new(&mut self.contacts.contacts);
        blocks::run_with_state(
            pool,
            ids.len().div_ceil(COLLIDE_GRAIN),
            1,
            &mut workers,
            |worker: &mut CollideWorker, range| {
                for unit in range {
                    let start = unit * COLLIDE_GRAIN;
                    for &id in &ids[start..ids.len().min(start + COLLIDE_GRAIN)] {
                        let contact = unsafe { contacts.get_mut(id as usize) };
                        collide_contact(&inputs, &contacts, id, contact, worker);
                    }
                }
            },
        );
        let mut large = std::mem::take(&mut self.collide_large);
        large.clear();
        for worker in &mut workers {
            large.append(&mut worker.large);
        }
        large.sort_unstable_by_key(|&(cells, id)| (std::cmp::Reverse(cells), id));
        let threads = pool.map_or(1, |pool| pool.thread_count() as usize);
        let (split_pairs, whole_pairs) =
            large.split_at((threads / LARGE_PAIRS_PER_THREAD).min(large.len()));
        let split = CollideInputs {
            pool,
            defer_large: false,
            ..inputs
        };
        for &(_, id) in split_pairs {
            let contact = unsafe { contacts.get_mut(id as usize) };
            collide_contact(&split, &contacts, id, contact, &mut workers[0]);
        }
        let whole = CollideInputs {
            defer_large: false,
            ..inputs
        };
        blocks::run_with_state(
            pool,
            whole_pairs.len(),
            1,
            &mut workers,
            |worker: &mut CollideWorker, range| {
                for unit in range {
                    let (_, id) = whole_pairs[unit];
                    let contact = unsafe { contacts.get_mut(id as usize) };
                    collide_contact(&whole, &contacts, id, contact, worker);
                }
            },
        );
        self.collide_large = large;
        let mut deferred = std::mem::take(&mut self.collide_deferred);
        for worker in &mut workers {
            stats.recycled_contacts += worker.recycled;
            worker.recycled = 0;
            self.changed_ids.append(&mut worker.changes);
            deferred.append(&mut worker.deferred);
        }
        let mut order: Vec<(u32, u32)> = deferred
            .iter()
            .enumerate()
            .map(|(place, &(id, _))| (id, place as u32))
            .collect();
        order.sort_unstable();
        for &(id, place) in &order {
            self.distribute_clusters(id, &deferred[place as usize].1);
        }
        deferred.clear();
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
