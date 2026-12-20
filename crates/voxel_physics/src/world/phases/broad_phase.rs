//! Broadphase proxies of the bodies: building them, keeping their fat boxes
//! around the tight boxes, and advancing kinematic bodies.

use crate::body::RigidHandle;
use crate::body::StaticHandle;
use crate::parallel::blocks;
use crate::shape;
use crate::shape::Cuboid;
use crate::world;
use std::ops::Range;

use voxel_math::{Aabb, Transform, Vec3, select_max, select_min};

use crate::body::WorldAccess;
use crate::collision::{BroadPhase, ProxyId, box_aabb, world_pose};
use crate::contact::{AWAKE_SET, NULL_LINK};

use crate::solver::KinematicMotion;
use crate::world::StepTime;

/// Largest margin a fat box extends beyond its tight box.
const MAX_AABB_MARGIN: f32 = 0.05;

/// Fraction of the box size a fat box extends beyond its tight box.
const AABB_MARGIN_FRACTION: f32 = 0.125;

/// Awake bodies per block when refreshing fat boxes.
const REFRESH_GRAIN: usize = 256;

/// Broadphase proxies of one body and the shape generation they were built
/// for.
#[derive(Clone, Debug, Default)]
pub(crate) struct BodyProxies {
    /// One proxy per shape, in shape order.
    pub proxies: Vec<ProxyId>,
    /// Shape generation of the body the proxies mirror; zero when none.
    pub shape_generation: u32,
}

/// A pending broadphase proxy move to a new fat box.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ProxyMove {
    /// Proxy to move.
    pub proxy: ProxyId,
    /// New fat box.
    pub fat: Aabb,
}

/// Computes how far a proxy fat box extends beyond its tight box: capped at
/// the maximum margin and proportional to the box size.
pub(crate) fn shape_margin(shape: &Cuboid) -> f32 {
    let extent = select_max(
        select_max(shape.half_extents.x, shape.half_extents.y),
        shape.half_extents.z,
    );
    select_min(MAX_AABB_MARGIN, AABB_MARGIN_FRACTION * 2.0 * extent)
}

/// Returns the world box of a body shape grown by the speculative distance
/// and swept along `travel`, the distance the body is expected to move in
/// the coming step, so that pairs it will reach are found before it does.
fn tight_bounds(body: &Transform, shape: &Cuboid, speculative: f32, travel: Vec3) -> Aabb {
    let bounds = box_aabb(&world_pose(body, shape)).grow(speculative);
    bounds.merge(&Aabb::new(bounds.min + travel, bounds.max + travel))
}

/// Steps of travel beyond the coming one a fat box of a moving body reaches
/// ahead, so that a fast body moves its proxy once every few steps and not
/// every step.
const FAT_LEAD_STEPS: f32 = 3.0;

/// Steps of travel beyond the coming one the fat box of a debris body
/// reaches ahead.
const DEBRIS_LEAD_STEPS: f32 = 8.0;

/// Half diagonals of its shape the fat box of a debris body may reach ahead.
const DEBRIS_LEAD_DIAGONALS: f32 = 6.0;

/// Half diagonals of its shape the fat box of a debris body extends beyond
/// its tight box on every side, which holds the box of a piece that tumbles
/// in place.
const DEBRIS_MARGIN_DIAGONALS: f32 = 0.5;

/// Returns the fat box of a tight box of a body shape: grown by the shape's
/// margin and stretched along `travel` by [`FAT_LEAD_STEPS`] more steps, but
/// no farther than the half diagonal of the shape, so that a fast small body
/// does not drag a box that overlaps everything along its way. A debris body
/// pairs with the static shapes alone, of which a larger box meets few more
/// than a small one, so its box is grown by [`DEBRIS_MARGIN_DIAGONALS`] half
/// diagonals, reaches [`DEBRIS_LEAD_STEPS`] steps and
/// [`DEBRIS_LEAD_DIAGONALS`] half diagonals ahead and is moved that much
/// less often.
fn fat_bounds(tight: &Aabb, shape: &Cuboid, travel: Vec3, debris: bool) -> Aabb {
    let margin = if debris {
        select_max(
            shape_margin(shape),
            DEBRIS_MARGIN_DIAGONALS * shape.half_extents.length(),
        )
    } else {
        shape_margin(shape)
    };
    let fat = tight.grow(margin);
    let (steps, diagonals) = if debris {
        (DEBRIS_LEAD_STEPS, DEBRIS_LEAD_DIAGONALS)
    } else {
        (FAT_LEAD_STEPS, 1.0)
    };
    let lead = travel * steps;
    let most = shape.half_extents.length() * diagonals;
    let length = lead.length();
    let lead = if length > most {
        lead * (most / length)
    } else {
        lead
    };
    fat.merge(&Aabb::new(fat.min + lead, fat.max + lead))
}

/// Destroys all proxies of an entry and resets its generation.
pub(crate) fn destroy_proxies(broad_phase: &mut BroadPhase, entry: &mut BodyProxies) {
    for &proxy in &entry.proxies {
        broad_phase.destroy_proxy(proxy);
    }
    entry.proxies.clear();
    entry.shape_generation = 0;
}

/// Grows a proxy list to hold a slot.
fn ensure_entry(entries: &mut Vec<BodyProxies>, index: usize) {
    if entries.len() <= index {
        entries.resize_with(index + 1, BodyProxies::default);
    }
}

impl world::World {
    /// Rebuilds the proxies of a rigid body when its shapes changed, dropping
    /// its contacts first. A body that cannot collide or is not simulated
    /// keeps no proxies. A new proxy's fat box is not stretched ahead: a
    /// burst of new fast bodies would otherwise all overlap each other's
    /// leads in the step they are made.
    pub(crate) fn sync_rigid_proxies(&mut self, handle: RigidHandle) {
        let index = handle.index as usize;
        ensure_entry(&mut self.rigid_proxies, index);
        let body = self.rigid_bodies.at(handle);
        let generation = WorldAccess::shape_generation(body);
        let collidable = WorldAccess::has_collision(body);
        if self.rigid_proxies[index].shape_generation == generation {
            return;
        }
        destroy_proxies(&mut self.broad_phase, &mut self.rigid_proxies[index]);
        self.remove_rigid_contacts(handle);
        self.rigid_proxies[index].shape_generation = generation;
        let body = self.rigid_bodies.at(handle);
        if !collidable || !body.simulated() {
            return;
        }
        let speculative = self.speculative_distance();
        let travel = self.step_travel(body);
        for (shape_index, shape) in body.boxes().iter().enumerate() {
            let tight = tight_bounds(body.transform(), shape, speculative, travel);
            let fat = fat_bounds(&tight, shape, Vec3::ZERO, false);
            let reference = shape::Ref {
                rigid: handle,
                fixed: StaticHandle::default(),
                shape: shape_index as u32,
            };
            let proxy = self
                .broad_phase
                .create_proxy(reference, &fat, false, body.debris());
            self.rigid_proxies[index].proxies.push(proxy);
        }
    }

    /// Rebuilds the proxies of a static body when its shapes or pose changed,
    /// dropping its contacts first. A body that is not simulated keeps no
    /// proxies.
    pub(crate) fn sync_static_proxies(&mut self, handle: StaticHandle) {
        let index = handle.index as usize;
        ensure_entry(&mut self.static_proxies, index);
        let generation = WorldAccess::static_shape_generation(self.static_bodies.at(handle));
        if self.static_proxies[index].shape_generation == generation {
            return;
        }
        destroy_proxies(&mut self.broad_phase, &mut self.static_proxies[index]);
        self.remove_static_contacts(handle);
        self.static_proxies[index].shape_generation = generation;
        let body = self.static_bodies.at(handle);
        if !body.simulated() {
            return;
        }
        let speculative = self.speculative_distance();
        for (shape_index, shape) in body.boxes().iter().enumerate() {
            let fat = tight_bounds(body.transform(), shape, speculative, Vec3::ZERO);
            let reference = shape::Ref {
                rigid: RigidHandle::default(),
                fixed: handle,
                shape: shape_index as u32,
            };
            let proxy = self
                .broad_phase
                .create_proxy(reference, &fat, body.kinematic(), false);
            self.static_proxies[index].proxies.push(proxy);
        }
    }

    /// Brings the contacts of a static body up to date with the cells of its
    /// voxel shapes that were changed in place: a contact whose rigid shape
    /// lies near a changed box has its manifold rebuilt by the next
    /// narrowphase, and the body of that shape is woken when it sleeps, since
    /// what it rested on may be gone. Every other contact of the body keeps
    /// its manifold, and every other sleeping body goes on sleeping.
    ///
    /// The rigid shapes near a changed box are found in the broadphase and
    /// their contacts with the body looked up by pair, so a body with
    /// thousands of contacts costs no more than the few that are near. The
    /// contacts are brought up to date in the order of the body's edge list.
    pub(crate) fn apply_static_patches(&mut self, handle: StaticHandle) {
        let body = self.static_bodies.at_mut(handle);
        if body.patched.is_empty() {
            return;
        }
        let patched = std::mem::take(&mut body.patched);
        let transform = *body.transform();
        let shape_count = body.boxes().len() as u32;
        let reach = self.speculative_distance();
        let slot = handle.index as usize;
        if slot >= self.contacts.static_edges.len() {
            return;
        }
        let mut near = std::mem::take(&mut self.patched_contacts);
        near.clear();
        let table = &self.contacts;
        for part in &patched {
            let changed = box_aabb(&world_pose(&transform, part)).grow(reach);
            self.broad_phase.query_dynamic(&changed, |reference| {
                for shape in 0..shape_count {
                    let key = shape::pair_key(shape::Pair {
                        a: *reference,
                        b: shape::Ref {
                            rigid: RigidHandle::default(),
                            fixed: handle,
                            shape,
                        },
                    });
                    let Some(&id) = table.contact_index.get(&key) else {
                        continue;
                    };
                    let contact = &table.contacts[id as usize];
                    near.push((contact.edge_local[1], id));
                    for sibling in contact.siblings {
                        if sibling != NULL_LINK {
                            near.push((table.contacts[sibling as usize].edge_local[1], sibling));
                        }
                    }
                }
                true
            });
        }
        near.sort_unstable();
        near.dedup();
        for &(_, id) in &near {
            let contact = &mut self.contacts.contacts[id as usize];
            contact.cache.valid = false;
            let (siblings, rigid) = (contact.siblings, contact.shape_a.rigid.index);
            for sibling in siblings {
                if sibling != NULL_LINK {
                    self.contacts.contacts[sibling as usize].cache.valid = false;
                }
            }
            self.wake_set_of_slot(rigid);
        }
        self.patched_contacts = near;
    }

    /// Moves the proxies of a kinematic body that left their fat boxes.
    pub(crate) fn move_static_proxies(&mut self, handle: StaticHandle) {
        let speculative = self.speculative_distance();
        let body = self.static_bodies.at(handle);
        let entry = &self.static_proxies[handle.index as usize];
        for (shape, &proxy) in body.boxes().iter().zip(&entry.proxies) {
            let tight = tight_bounds(body.transform(), shape, speculative, Vec3::ZERO);
            if !self.broad_phase.fat_aabb(proxy).contains(&tight) {
                self.broad_phase
                    .move_proxy(proxy, &tight.grow(shape_margin(shape)));
            }
        }
    }

    /// Derives velocities of simulated kinematic bodies and records their
    /// motion for the solver.
    pub(crate) fn advance_kinematic_bodies(&mut self, time: StepTime) {
        self.static_motions.clear();
        self.static_motions
            .resize(self.static_proxies.len(), KinematicMotion::default());
        for position in 0..self.static_bodies.handles().len() {
            let handle = self.static_bodies.handles()[position];
            let body = self.static_bodies.at_mut(handle);
            if !body.kinematic() || !body.simulated() {
                continue;
            }
            WorldAccess::advance_kinematic(body, time.inv_dt);
            self.changed_statics.push(handle);
            let motion = KinematicMotion {
                velocity: body.linear_velocity(),
                angular_velocity: body.angular_velocity(),
                center: body.transform().origin,
            };
            let index = handle.index as usize;
            if self.static_motions.len() <= index {
                self.static_motions
                    .resize(index + 1, KinematicMotion::default());
            }
            self.static_motions[index] = motion;
        }
    }

    /// Advances kinematic bodies, syncs and moves static proxies, and wakes
    /// bodies resting on moving ones.
    pub(crate) fn sync_static_bodies(&mut self, time: StepTime) {
        self.advance_kinematic_bodies(time);
        for position in 0..self.static_bodies.handles().len() {
            let handle = self.static_bodies.handles()[position];
            self.sync_static_proxies(handle);
            self.apply_static_patches(handle);
            let body = self.static_bodies.at(handle);
            if body.kinematic() && body.simulated() {
                self.move_static_proxies(handle);
            }
        }
        self.wake_kinematic_contacts();
        self.wake_kinematic_joints();
    }

    /// Wakes sleeping sets touching kinematic bodies that are moving.
    pub(crate) fn wake_kinematic_contacts(&mut self) {
        for position in 0..self.static_bodies.handles().len() {
            let handle = self.static_bodies.handles()[position];
            let body = self.static_bodies.at(handle);
            let index = handle.index as usize;
            if !body.kinematic() || !body.moving() || index >= self.contacts.static_edges.len() {
                continue;
            }
            for edge in 0..self.contacts.static_edges[index].len() {
                let key = self.contacts.static_edges[index][edge];
                let slot = self.contacts.contacts[(key >> 1) as usize]
                    .shape_a
                    .rigid
                    .index;
                self.wake_set_of_slot(slot);
            }
        }
    }

    /// Wakes the sleeping set of a body slot when it is in one.
    pub(crate) fn wake_set_of_slot(&mut self, slot: u32) {
        let set = self.bodies[slot as usize].set;
        if set != AWAKE_SET && set != NULL_LINK {
            self.wake_set(set);
        }
    }

    /// Collects the fat box refreshes of the awake bodies in a block: every
    /// proxy whose tight box escaped its fat box gets a new, larger one.
    fn collect_proxy_moves(&self, range: Range<usize>, speculative: f32) -> Vec<ProxyMove> {
        let mut moves = Vec::new();
        for index in range {
            let slot = self.awake_bodies[index] as usize;
            if slot >= self.rigid_proxies.len() {
                continue;
            }
            let body = self.rigid_bodies.at(self.bodies[slot].handle);
            let entry = &self.rigid_proxies[slot];
            let travel = self.step_travel(body);
            for (shape, &proxy) in body.boxes().iter().zip(&entry.proxies) {
                let tight = tight_bounds(body.transform(), shape, speculative, travel);
                if !self.broad_phase.fat_aabb(proxy).contains(&tight) {
                    moves.push(ProxyMove {
                        proxy,
                        fat: fat_bounds(&tight, shape, travel, body.debris()),
                    });
                }
            }
        }
        moves
    }

    /// Enlarges the fat boxes of awake bodies whose tight boxes escaped them.
    /// Blocks of awake bodies are scanned independently, on the pool when
    /// there are at least two blocks of them, and their moves are applied in
    /// block order.
    pub(crate) fn refresh_proxy_bounds(&mut self) {
        let count = self.awake_bodies.len();
        if count == 0 {
            return;
        }
        let speculative = self.speculative_distance();
        let blocks = blocks::map(self.pool(), count, REFRESH_GRAIN, |range| {
            self.collect_proxy_moves(range, speculative)
        });
        for block in blocks {
            for proxy_move in block {
                self.broad_phase
                    .move_proxy(proxy_move.proxy, &proxy_move.fat);
            }
        }
    }
}
