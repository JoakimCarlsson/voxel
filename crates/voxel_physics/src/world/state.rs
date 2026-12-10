//! The physics world: body storage, settings and the public accessors. The
//! step and its phases live in the `world` module and its `phases`.

use std::mem;
use std::sync::Arc;

use crate::body::RigidHandle;
use crate::body::RigidTag;
use crate::body::StaticHandle;
use crate::body::StaticTag;
use crate::collision;
use crate::contact;
use crate::solver;
use crate::world;
use voxel_math::{Vec3, select_max};
use voxel_tasks::{Hook, Pool};

use voxel_slot::tagged::{SlotMap, StaleHandle};

use crate::body::{ChangeLog, Rigid, RigidState, Static};
use crate::collision::BroadPhase;
use crate::contact::{Impact, NULL_LINK};

use crate::settings::Settings;
use crate::solver::{BodyDelta, BodyInput, KinematicMotion};
use crate::world::{BodyProxies, BodyRecord, Island, ShapeLookup, SleepingSet, destroy_proxies};

/// Most threads the automatic thread count picks.
const MAX_AUTOMATIC_THREADS: u32 = 16;

/// Awake bodies below which a step runs on the calling thread alone, unless
/// the step before it was a long one.
const PARALLEL_BODIES: usize = 256;

/// Milliseconds a step on the calling thread alone takes from which the next
/// runs on the pool whatever its body count.
const BUSY_STEP_MS: f64 = 0.5;

/// Milliseconds a step on the pool takes down to which the next stays on it
/// whatever its body count.
const BUSY_POOL_STEP_MS: f64 = 0.2;

/// Whether the step after one that took `step_ms` milliseconds, `busy`
/// telling whether that one was taken for busy, runs on the pool whatever
/// its body count.
pub(crate) fn busy_after(step_ms: f64, busy: bool) -> bool {
    step_ms
        >= if busy {
            BUSY_POOL_STEP_MS
        } else {
            BUSY_STEP_MS
        }
}

/// Returns the worker pool the phases of a step with `awake` awake bodies
/// run on: none when there are fewer than [`PARALLEL_BODIES`] and the step
/// before was not `busy`, since waking the workers for so little work costs
/// more than it saves. A few bodies can be a lot of work, as a handful of
/// large voxel chunks falling are, and the body count does not tell: the
/// time the last step took does. The phases give the same results with or
/// without the pool.
pub(crate) fn step_pool(pool: &Option<Pool>, awake: usize, busy: bool) -> Option<&Pool> {
    pool.as_ref().filter(|_| busy || awake >= PARALLEL_BODIES)
}

/// The worker threads of a world, lent out between steps to run jobs that
/// have nothing to do with the step, such as the destruction of the voxel
/// bodies the world simulates.
///
/// A world without worker threads runs every job on the calling thread.
#[derive(Clone, Copy)]
pub struct Workers<'a> {
    /// The pool of the world, when it has one.
    pool: Option<&'a Pool>,
}

impl Workers<'_> {
    /// Calls `job` once with every index below `count` and returns when
    /// every call has returned. The calls run at once on the workers and the
    /// calling thread, in any order.
    ///
    /// # Panics
    ///
    /// When called from inside a job of the same workers.
    pub fn each(&self, count: usize, job: &(dyn Fn(usize) + Sync)) {
        match self.pool {
            Some(pool) if count > 1 => pool.parallel_for(count, 1, |begin, end| {
                for index in begin..end {
                    job(index);
                }
            }),
            _ => {
                for index in 0..count {
                    job(index);
                }
            }
        }
    }

    /// Counts the threads a job runs on, the calling one among them.
    pub fn thread_count(&self) -> u32 {
        self.pool.map_or(1, Pool::thread_count)
    }
}

/// The available parallelism up to which every thread is used.
const EVERY_THREAD_LIMIT: u32 = 8;

/// The thread count picked for a machine that runs `available` threads at
/// once. Up to [`EVERY_THREAD_LIMIT`] all are used. Beyond that, seven in ten
/// are, never fewer than that limit nor more than
/// [`MAX_AUTOMATIC_THREADS`]: the threads of a large processor are in part
/// second threads of a core or slower cores, the step is held back by the
/// slowest thread of each stage, and the game and the renderer need threads
/// of their own. A step on every thread of such a machine is slower than one
/// on most of them.
fn automatic_threads(available: u32) -> u32 {
    if available <= EVERY_THREAD_LIMIT {
        return available.max(1);
    }
    (available * 7 / 10).clamp(EVERY_THREAD_LIMIT, MAX_AUTOMATIC_THREADS)
}

/// Smallest fixed step the settings keep.
const MIN_FIXED_STEP_SECONDS: f32 = 1e-5;

/// A deterministic rigid body simulation of box shapes: bodies, broadphase,
/// persistent contacts and islands, the soft step solver, sleeping and
/// continuous collision.
pub struct World {
    /// Rigid bodies.
    pub(crate) rigid_bodies: SlotMap<Rigid, RigidTag>,
    /// Static and kinematic bodies.
    pub(crate) static_bodies: SlotMap<Static, StaticTag>,
    /// Joints.
    pub(crate) joints: SlotMap<crate::joint::Record, crate::joint::Tag>,
    /// The joints of each static body slot.
    pub(crate) static_joints: Vec<Vec<crate::joint::Handle>>,
    /// The joints the last step solved, as the solver saw them, in the
    /// order of their slots.
    pub(crate) joint_sims: Vec<crate::joint::Sim>,
    /// Active settings after clamping.
    pub(crate) settings: Settings,
    /// Counters of the last step.
    pub(crate) stats: world::Stats,
    /// Phase timings of the last step.
    pub(crate) timings: world::Timings,
    /// Pause and single-step controls.
    pub(crate) debug: world::Debug,
    /// Number of steps run.
    pub(crate) step_index: u64,
    /// Broadphase of all shapes.
    pub(crate) broad_phase: BroadPhase,
    /// Broadphase proxies of each rigid body slot.
    pub(crate) rigid_proxies: Vec<BodyProxies>,
    /// Broadphase proxies of each static body slot.
    pub(crate) static_proxies: Vec<BodyProxies>,
    /// Motion of each static body slot for the solver.
    pub(crate) static_motions: Vec<KinematicMotion>,
    /// Contact storage, lists and the constraint graph.
    pub(crate) contacts: contact::Table,
    /// Bookkeeping of each rigid body slot.
    pub(crate) bodies: Vec<BodyRecord>,
    /// Slots of the awake bodies.
    pub(crate) awake_bodies: Vec<u32>,
    /// Island slots, live or free.
    pub(crate) islands: Vec<Island>,
    /// Free island ids, reused last in first out.
    pub(crate) free_islands: Vec<u32>,
    /// Ids of the awake islands.
    pub(crate) awake_islands: Vec<u32>,
    /// Sleeping sets; index zero is the unused awake set.
    pub(crate) sleeping_sets: Vec<SleepingSet>,
    /// Free sleeping set ids, reused last in first out.
    pub(crate) free_sets: Vec<u32>,
    /// Number of live islands.
    pub(crate) live_islands: u32,
    /// Bodies in sleeping sets.
    pub(crate) sleeping_body_count: u32,
    /// Touching contacts in sleeping sets.
    pub(crate) sleeping_touching: u32,
    /// Manifold points of the touching contacts in sleeping sets.
    pub(crate) sleeping_points: u32,
    /// Manifold points of the touching contacts the last step gathered events
    /// for that have not gone to sleep since.
    pub(crate) awake_points: u32,
    /// Island the next step splits, chosen by the last sleep pass.
    pub(crate) split_island_id: u32,
    /// Slots of bodies that changed since the world last looked.
    pub(crate) change_log: ChangeLog,
    /// Slots of bodies whose state changed since the mirror last took them.
    pub(crate) changed_slots: Vec<u32>,
    /// One flag per body slot: whether the slot is in `changed_slots`.
    pub(crate) changed_flags: Vec<bool>,
    /// Static bodies whose derived velocities changed since the mirror last
    /// took them.
    pub(crate) changed_statics: Vec<StaticHandle>,
    /// One flag per island id: whether the island stays awake.
    pub(crate) island_awake: Vec<std::sync::atomic::AtomicU8>,
    /// The contacts near the cells of a static body that were changed in
    /// place, with their positions in the edge list of the body; kept between
    /// steps so that a step allocates nothing once it has grown.
    pub(crate) patched_contacts: Vec<(u32, u32)>,
    /// Encoded contact changes found by the narrowphase, sorted.
    pub(crate) changed_ids: Vec<u32>,
    /// The buffers of each thread of the narrowphase.
    pub(crate) collide_workers: Vec<crate::world::phases::pairs::CollideWorker>,
    /// Ids of the awake contacts of the step, reused between steps.
    pub(crate) collide_ids: Vec<u32>,
    /// Manifolds waiting for a contact to be created, reused between steps.
    pub(crate) collide_deferred: Vec<(u32, crate::collision::voxel_narrow::Clusters)>,
    /// The costly voxel pairs of the narrowphase, scanned after the others:
    /// the cells the fat boxes of each overlap by and the id of its contact.
    pub(crate) collide_large: Vec<(u32, u32)>,
    /// Indices into the active bodies of the bullets that moved fast.
    pub(crate) bullet_indices: Vec<u32>,
    /// Indices into the active bodies of those that moved fast in the step,
    /// reused between steps.
    pub(crate) fast_indices: Vec<u32>,
    /// Travel of each active body at the start of the bullet phase.
    pub(crate) travel_snapshot: Vec<Vec3>,
    /// How each rigid body slot is expected to move in the coming step,
    /// filled at the start of the narrowphase: its travel and its angular
    /// speed times the step, zero for a body that is not awake.
    pub(crate) body_motions: Vec<(Vec3, f32)>,
    /// Ended events found while applying contact changes.
    pub(crate) ended_events: Vec<contact::Event>,
    /// Ids of the touching contacts, colour by colour.
    pub(crate) touching_ids: Vec<u32>,
    /// Impact samples of the last step.
    pub(crate) impacts: Vec<Impact>,
    /// Contact events of the last step.
    pub(crate) contact_events: Vec<contact::Event>,
    /// Pose change of each active body in the last solve.
    pub(crate) deltas: Vec<BodyDelta>,
    /// Slots of the bodies that took part in the last solve, in solver order.
    pub(crate) active_slots: Vec<u32>,
    /// Solver input of each active body.
    pub(crate) body_inputs: Vec<BodyInput>,
    /// Index in the active bodies of each rigid body slot.
    pub(crate) body_local: Vec<u32>,
    /// The contact solver.
    pub(crate) contact_solver: solver::Solver,
    /// Worker pool of the parallel phases, absent when they run on the caller.
    pub(crate) task_pool: Option<Pool>,
    /// Thread count the pool was created for.
    pub(crate) task_pool_threads: u32,
    /// Whether the last step took long enough for the next to run on the
    /// pool whatever its body count.
    pub(crate) busy: bool,
    /// Receiver of the profiler zones, if any.
    pub(crate) hook: Option<Arc<dyn Hook>>,
}

impl Default for World {
    /// Creates an empty world.
    fn default() -> Self {
        Self::new()
    }
}

impl World {
    /// Creates an empty world with the default settings.
    pub fn new() -> Self {
        Self {
            rigid_bodies: SlotMap::new(),
            static_bodies: SlotMap::new(),
            joints: SlotMap::new(),
            static_joints: Vec::new(),
            joint_sims: Vec::new(),
            settings: Settings::default(),
            stats: world::Stats::default(),
            timings: world::Timings::default(),
            debug: world::Debug::default(),
            step_index: 0,
            broad_phase: BroadPhase::new(),
            rigid_proxies: Vec::new(),
            static_proxies: Vec::new(),
            static_motions: Vec::new(),
            contacts: contact::Table::new(),
            bodies: Vec::new(),
            awake_bodies: Vec::new(),
            islands: Vec::new(),
            free_islands: Vec::new(),
            awake_islands: Vec::new(),
            sleeping_sets: vec![SleepingSet::default()],
            free_sets: Vec::new(),
            live_islands: 0,
            sleeping_body_count: 0,
            sleeping_touching: 0,
            sleeping_points: 0,
            awake_points: 0,
            split_island_id: NULL_LINK,
            change_log: ChangeLog::new(),
            changed_slots: Vec::new(),
            changed_flags: Vec::new(),
            changed_statics: Vec::new(),
            island_awake: Vec::new(),
            patched_contacts: Vec::new(),
            changed_ids: Vec::new(),
            collide_workers: Vec::new(),
            collide_ids: Vec::new(),
            collide_deferred: Vec::new(),
            collide_large: Vec::new(),
            bullet_indices: Vec::new(),
            travel_snapshot: Vec::new(),
            body_motions: Vec::new(),
            ended_events: Vec::new(),
            touching_ids: Vec::new(),
            fast_indices: Vec::new(),
            impacts: Vec::new(),
            contact_events: Vec::new(),
            deltas: Vec::new(),
            active_slots: Vec::new(),
            body_inputs: Vec::new(),
            body_local: Vec::new(),
            contact_solver: solver::Solver::new(),
            task_pool: None,
            task_pool_threads: 0,
            busy: false,
            hook: None,
        }
    }

    /// Creates a rigid body and registers it with the world.
    pub fn create_rigid_body(&mut self) -> RigidHandle {
        self.create_body()
    }

    /// Returns a rigid body.
    ///
    /// # Panics
    ///
    /// Panics when the handle is stale.
    pub fn rigid_body(&self, handle: RigidHandle) -> &Rigid {
        self.rigid_bodies.at(handle)
    }

    /// Returns a rigid body for modification.
    ///
    /// # Panics
    ///
    /// Panics when the handle is stale.
    pub fn rigid_body_mut(&mut self, handle: RigidHandle) -> &mut Rigid {
        self.rigid_bodies.at_mut(handle)
    }

    /// Returns a rigid body, or `None` for a stale handle.
    pub fn find_rigid_body(&self, handle: RigidHandle) -> Option<&Rigid> {
        self.rigid_bodies.find(handle)
    }

    /// Tells whether a handle refers to a live rigid body.
    pub fn has_rigid_body(&self, handle: RigidHandle) -> bool {
        self.rigid_bodies.contains(handle)
    }

    /// Removes a rigid body together with its proxies, contacts and joints.
    ///
    /// # Errors
    ///
    /// Returns [`StaleHandle`] when the handle is not live.
    pub fn destroy_rigid_body(&mut self, handle: RigidHandle) -> Result<(), StaleHandle> {
        if !self.rigid_bodies.contains(handle) {
            return Err(StaleHandle);
        }
        self.destroy_body(handle);
        Ok(())
    }

    /// Lists the live rigid bodies in insertion-swap order.
    pub fn rigid_bodies(&self) -> &[RigidHandle] {
        self.rigid_bodies.handles()
    }

    /// Lists the live rigid bodies in ascending slot index order.
    pub fn ordered_rigid_bodies(&self) -> Vec<RigidHandle> {
        let mut handles = self.rigid_bodies.handles().to_vec();
        handles.sort_by_key(|handle| handle.index);
        handles
    }

    /// Reads the state of a rigid body as one plain record, or `None` for a
    /// stale handle.
    pub fn rigid_state(&self, handle: RigidHandle) -> Option<RigidState> {
        self.rigid_bodies.find(handle).map(Rigid::state)
    }

    /// Records that the state of a body slot changed.
    pub(crate) fn mark_changed(&mut self, slot: u32) {
        let index = slot as usize;
        if self.changed_flags.len() <= index {
            self.changed_flags.resize(index + 1, false);
        }
        if !self.changed_flags[index] {
            self.changed_flags[index] = true;
            self.changed_slots.push(slot);
        }
    }

    /// Takes the handles of the live rigid bodies whose state changed since
    /// the last call, in ascending slot order. A body changes when it is
    /// edited, when the solver or the continuous phase moves it, when it falls
    /// asleep and when it wakes. A body whose edits the world has yet to
    /// apply is listed now and again once they are applied.
    pub fn take_changed_bodies(&mut self) -> Vec<RigidHandle> {
        let mut slots = mem::take(&mut self.changed_slots);
        for &slot in &slots {
            self.changed_flags[slot as usize] = false;
        }
        self.change_log.copy_to(&mut slots);
        slots.sort_unstable();
        slots.dedup();
        let mut handles = Vec::with_capacity(slots.len());
        for slot in slots {
            if let Some(record) = self.bodies.get(slot as usize)
                && record.alive
            {
                handles.push(record.handle);
            }
        }
        handles
    }

    /// Takes the handles of the live static bodies whose state changed since
    /// the last call, in ascending slot order. A static body changes during a
    /// step only when it is kinematic and simulated, because the step derives
    /// its velocities from its pose; every other change comes from an edit of
    /// the body itself.
    pub fn take_changed_statics(&mut self) -> Vec<StaticHandle> {
        let mut handles = mem::take(&mut self.changed_statics);
        handles.sort_unstable();
        handles.dedup();
        handles.retain(|handle| self.static_bodies.contains(*handle));
        handles
    }

    /// Creates a static body.
    pub fn create_static_body(&mut self) -> StaticHandle {
        self.static_bodies.emplace(Static::new())
    }

    /// Returns a static body.
    ///
    /// # Panics
    ///
    /// Panics when the handle is stale.
    pub fn static_body(&self, handle: StaticHandle) -> &Static {
        self.static_bodies.at(handle)
    }

    /// Returns a static body for modification.
    ///
    /// # Panics
    ///
    /// Panics when the handle is stale.
    pub fn static_body_mut(&mut self, handle: StaticHandle) -> &mut Static {
        self.static_bodies.at_mut(handle)
    }

    /// Returns a static body, or `None` for a stale handle.
    pub fn find_static_body(&self, handle: StaticHandle) -> Option<&Static> {
        self.static_bodies.find(handle)
    }

    /// Tells whether a handle refers to a live static body.
    pub fn has_static_body(&self, handle: StaticHandle) -> bool {
        self.static_bodies.contains(handle)
    }

    /// Removes a static body together with its proxies, contacts and
    /// joints.
    ///
    /// # Errors
    ///
    /// Returns [`StaleHandle`] when the handle is not live.
    pub fn destroy_static_body(&mut self, handle: StaticHandle) -> Result<(), StaleHandle> {
        if !self.static_bodies.contains(handle) {
            return Err(StaleHandle);
        }
        self.remove_static_joints(handle);
        self.static_bodies.erase(handle)?;
        self.remove_static_contacts(handle);
        if let Some(entry) = self.static_proxies.get_mut(handle.index as usize) {
            destroy_proxies(&mut self.broad_phase, entry);
        }
        Ok(())
    }

    /// Lists the live static bodies in insertion-swap order.
    pub fn static_bodies(&self) -> &[StaticHandle] {
        self.static_bodies.handles()
    }

    /// Lists the live static bodies in ascending slot index order.
    pub fn ordered_static_bodies(&self) -> Vec<StaticHandle> {
        let mut handles = self.static_bodies.handles().to_vec();
        handles.sort_by_key(|handle| handle.index);
        handles
    }

    /// Replaces the settings, raising the substeps and steps per frame to at
    /// least one and the fixed step to at least ten microseconds.
    pub fn set_settings(&mut self, settings: &Settings) {
        self.settings = *settings;
        self.settings.substeps = settings.substeps.max(1);
        self.settings.max_steps_per_frame = settings.max_steps_per_frame.max(1);
        self.settings.fixed_step_seconds =
            select_max(settings.fixed_step_seconds, MIN_FIXED_STEP_SECONDS);
        self.contact_solver.set_lane_preference(settings.simd_lanes);
    }

    /// Resolves the thread count of the settings: zero picks one from the
    /// available parallelism with [`automatic_threads`]. The parallelism is
    /// read once per process: reading it walks the scheduler affinity and the
    /// control groups, which costs more than a small step.
    fn resolved_thread_count(&self) -> u32 {
        static AVAILABLE: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
        match self.settings.worker_threads {
            0 => automatic_threads(*AVAILABLE.get_or_init(|| {
                std::thread::available_parallelism().map_or(1, |count| count.get() as u32)
            })),
            threads => threads,
        }
    }

    /// Returns the worker pool the phases of the step run on, as
    /// [`step_pool`] picks it.
    pub(crate) fn pool(&self) -> Option<&Pool> {
        step_pool(&self.task_pool, self.awake_bodies.len(), self.busy)
    }

    /// Lends out the worker threads of the world, which it has once it has
    /// taken a step with more than one thread.
    pub fn workers(&self) -> Workers<'_> {
        Workers {
            pool: self.task_pool.as_ref(),
        }
    }

    /// Creates, replaces or drops the worker pool so that it matches the
    /// thread count of the settings. One thread or fewer needs no pool.
    pub(crate) fn sync_task_pool(&mut self) {
        let threads = self.resolved_thread_count();
        if threads <= 1 {
            self.task_pool = None;
            self.task_pool_threads = 0;
        } else if self.task_pool.is_none() || self.task_pool_threads != threads {
            self.task_pool = None;
            self.task_pool = Some(match &self.hook {
                Some(hook) => Pool::with_hook(threads, Arc::clone(hook)),
                None => Pool::new(threads),
            });
            self.task_pool_threads = threads;
        }
    }

    /// Installs or removes the receiver of the profiler zones. The worker pool
    /// is recreated with it on the next step.
    pub fn set_hook(&mut self, hook: Option<Arc<dyn Hook>>) {
        self.contact_solver.set_hook(hook.clone());
        self.hook = hook;
        self.task_pool = None;
        self.task_pool_threads = 0;
    }

    /// Runs a phase inside a profiler zone when a hook is installed.
    pub(crate) fn zone<R>(&mut self, zone: u32, phase: impl FnOnce(&mut Self) -> R) -> R {
        if let Some(hook) = &self.hook {
            hook.zone_begin(zone);
        }
        let result = phase(self);
        if let Some(hook) = &self.hook {
            hook.zone_end();
        }
        result
    }

    /// Returns the active settings.
    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Sets the gravity.
    pub fn set_gravity(&mut self, gravity: Vec3) {
        self.settings.gravity = gravity;
    }

    /// Returns the gravity.
    pub fn gravity(&self) -> Vec3 {
        self.settings.gravity
    }

    /// Returns the pause and single-step controls.
    pub fn debug(&self) -> &world::Debug {
        &self.debug
    }

    /// Returns the pause and single-step controls for modification.
    pub fn debug_mut(&mut self) -> &mut world::Debug {
        &mut self.debug
    }

    /// Lists the contact events of the last step: ended events first, then
    /// the touching contacts in constraint graph order, then the persisted
    /// events of sleeping sets.
    pub fn contact_events(&self) -> &[contact::Event] {
        &self.contact_events
    }

    /// Lists the impact samples of the last step, one per touching manifold
    /// point that carried an impulse, in constraint graph order.
    pub fn impacts(&self) -> &[Impact] {
        &self.impacts
    }

    /// Returns the counters of the last step.
    pub fn stats(&self) -> &world::Stats {
        &self.stats
    }

    /// Returns the phase timings of the last step.
    pub fn timings(&self) -> &world::Timings {
        &self.timings
    }

    /// Returns the number of steps run.
    pub fn step_index(&self) -> u64 {
        self.step_index
    }

    /// Returns how far a rigid body is expected to move in the coming step.
    pub(crate) fn step_travel(&self, body: &Rigid) -> Vec3 {
        crate::world::resolve::rigid_travel(
            body,
            self.settings.gravity,
            self.settings.fixed_step_seconds,
        )
    }

    /// Returns the distance within which contacts are created before touching.
    pub(crate) fn speculative_distance(&self) -> f32 {
        4.0 * self.settings.linear_slop
    }

    /// Returns the collision tolerances of the current settings.
    pub(crate) fn tolerances(&self) -> collision::Tolerances {
        collision::Tolerances {
            speculative_distance: self.speculative_distance(),
            linear_slop: self.settings.linear_slop,
        }
    }

    /// Returns a read-only view that resolves shape references.
    pub(crate) fn shapes(&self) -> ShapeLookup<'_> {
        ShapeLookup {
            rigid_bodies: &self.rigid_bodies,
            static_bodies: &self.static_bodies,
        }
    }

    /// Returns the rigid body of an active body index.
    pub(crate) fn active_body(&self, index: usize) -> &Rigid {
        let slot = self.active_slots[index] as usize;
        self.rigid_bodies.at(self.bodies[slot].handle)
    }
}
