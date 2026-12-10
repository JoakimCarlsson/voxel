//! The voxel bodies of a scene and the physics step that keeps them whole: the
//! table of their state, the collision data of their grids, and the destruction
//! that turns the step's impacts and holes into damage, breaks and split-off
//! pieces.
//!
//! The grids, the physics bodies, the entities and the change log stay with
//! their owners. The [`Bodies`] table decides what each step does to them, in
//! the order the scene did it, and asks the [`Host`] to perform every
//! effect that touches an object the host owns.

mod colliders;
mod destruction;
mod structure;

use voxel_diagnostic::{active, names};
use voxel_math::{Transform, Vec3};
use voxel_slot::{Handle, SlotMap};

use crate::runtime::Failure;

pub use colliders::{
    Collider, ColliderMaterial, GridView, build as build_colliders,
    build_changed as build_changed_colliders,
};
pub use destruction::{
    Analysis, Blow, Break, Carve, Component, Crush, FailedCell, Group, Hole, Impact, ImpactParams,
    Motion, Piece, Pose, Replaced, Settings, ShapeRef, Split, Stats, Summary,
};
pub use structure::Settling;

/// A profiler zone open until it is dropped.
struct Scope(i32);

impl Scope {
    /// Opens a zone of the given name.
    fn begin(name: &str) -> Self {
        Self(active::begin_scope(names::intern(name)))
    }
}

impl Drop for Scope {
    /// Closes the zone when one was recorded.
    fn drop(&mut self) {
        if self.0 != -1 {
            active::end_scope(self.0);
        }
    }
}

/// Whether a voxel body is simulated, and how.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Fixed in place.
    Static,
    /// A rigid body.
    Dynamic,
    /// Moved by the game, pushing what it touches.
    Kinematic,
}

/// The state of one voxel body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Body {
    /// The grid of the body.
    pub grid: Handle,
    /// The rigid body of a dynamic body.
    pub rigid: Handle,
    /// The static body of a static or kinematic body.
    pub fixed: Handle,
    /// How the body is simulated.
    pub kind: Kind,
    /// The layer at or below which a group of cells is anchored; negative for
    /// none.
    pub anchor_below: i32,
    /// Whether a group of cells that reaches one of the four vertical faces of
    /// the grid is anchored as well.
    pub anchor_sides: bool,
    /// The version of the grid the colliders were built from; zero for none.
    pub collider_version: u64,
    /// The physics step during which the body was created.
    pub created_step: u64,
    /// Whether destruction made the body, so that it may be debris.
    pub fragment: bool,
    /// The body the body broke off, for one destruction made; that body may
    /// be gone since.
    pub source: Handle,
}

/// The actions the physics step asks of whoever owns the scene's objects.
pub trait Host {
    /// Resolves the transforms the entities wait to have written to their
    /// components.
    fn resolve_transforms(&mut self);
    /// Steps the physics world.
    fn step_physics(&mut self) -> Result<(), Failure>;
    /// Copies the poses of the simulated bodies into their entities.
    fn apply_body_transforms(&mut self) -> Result<(), Failure>;
    /// Re-establishes the owner entity and component handles of a body and its
    /// physics body.
    fn sync_owner(&mut self, handle: Handle, body: &Body);
    /// Describes a grid; the view is valid until the next call.
    fn grid_view(&mut self, grid: Handle) -> Option<GridView<'_>>;
    /// Replaces the shape of the physics body of each body with the collision
    /// data of its grid, in the order given, each with whether it is debris.
    /// The collision data of several bodies may be built side by side.
    ///
    /// # Errors
    ///
    /// How many of the bodies were done, with what failed for the next one.
    fn set_colliders(
        &mut self,
        bodies: Vec<(Body, Collider, bool)>,
    ) -> Result<(), (usize, Failure)>;
    /// The destruction settings.
    fn settings(&mut self) -> Settings;
    /// The impacts of the step that just ran whose closing speed is at least
    /// `minimum_closing_speed`, in the order the step recorded them.
    fn impacts(&mut self, minimum_closing_speed: f32) -> Vec<Impact>;
    /// Takes the blows struck since the last call, in the order they were
    /// struck.
    fn take_blows(&mut self) -> Vec<Blow>;
    /// Takes the holes carved since the last call, in the order they were
    /// carved.
    fn take_holes(&mut self) -> Vec<Hole>;
    /// A number that changes whenever the component an entity holds or the
    /// owner of a component is set to another value or cleared.
    fn link_revision(&mut self) -> u64;
    /// Appends the grids whose cells may have changed since the last call,
    /// each at least once.
    fn take_edited_grids(&mut self, grids: &mut Vec<Handle>);
    /// The corners of boxes that between them hold every cell of a grid
    /// written since it had the content version `version`; none when that is
    /// not known and every cell must be taken as changed.
    fn cells_changed_since(&mut self, grid: Handle, version: u64) -> Vec<([u32; 3], [u32; 3])>;
    /// The length of a physics step in seconds.
    fn fixed_step_seconds(&mut self) -> f32;
    /// The pose and velocities of a body's physics body.
    fn pose(&mut self, body: &Body) -> Pose;
    /// Starts a destruction pass: forgets the splits and the stress fields
    /// of the last one. The fractures being worked out are kept.
    fn begin_pass(&mut self);
    /// Ends a destruction pass: forgets the fracture kept last.
    fn end_pass(&mut self);
    /// Adds an impact to a stress field, which is made for the grid when the
    /// slot is the next one.
    fn add_damage(
        &mut self,
        slot: u32,
        grid: Handle,
        pose: &Transform,
        point: Vec3,
        impulse: f32,
        params: &ImpactParams,
    ) -> Result<(), Failure>;
    /// Notes holes to carve out of the grids of stress fields, each of
    /// `carves` one of `holes` out of one grid. A field is made for its grid
    /// when its slot is the next one, in the order of `carves`, and the
    /// holes of one field are carved in that order, when its fracture is
    /// worked out.
    fn add_holes(&mut self, carves: &[Carve], holes: &[Hole]) -> Result<(), Failure>;
    /// Notes a crush of the grid of a stress field, which is made for the
    /// grid when the slot is the next one. The crushes of one field are
    /// worked out in the order they were noted, after its holes, when its
    /// fracture is worked out. `pose` is that of the body that owns the grid.
    fn add_crush(
        &mut self,
        slot: u32,
        grid: Handle,
        pose: &Transform,
        crush: &Crush,
    ) -> Result<(), Failure>;
    /// Starts working out what the stress fields and holes of the pass
    /// break, for each of `wanted`, and takes the stress fields of the pass
    /// with it. The host may work them out on other threads while the scene
    /// goes on; a later pass collects them with
    /// [`Host::collect_fractures`], those of the slow lane apart from the
    /// others.
    fn start_fractures(&mut self, wanted: &[Analysis]);
    /// Collects what the fractures of one lane of the earliest pass not yet
    /// collected for that lane found, waiting for them when they are still
    /// being worked out, for [`Host::analyze`] to hand out. Called once for
    /// every call of [`Host::start_fractures`] that had a fracture of the
    /// lane, in the same order.
    fn collect_fractures(&mut self, slow: bool);
    /// What the fracture of a stress field of the pass collected last found,
    /// keeping the fracture; none when nothing fails or nothing was started.
    /// The grid, the anchors and whether the body is dynamic are those of
    /// the body now: when they are not what the fracture was started with,
    /// or the grid has been written since, the fracture is found again. A
    /// group is anchored by a cell at or below the layer `anchor_below` and,
    /// with `anchor_sides`, by a cell on a vertical face of the grid.
    fn analyze(
        &mut self,
        slot: u32,
        grid: Handle,
        anchor_below: i32,
        anchor_sides: bool,
        dynamic: bool,
    ) -> Result<Option<Summary>, Failure>;
    /// The cells the kept fracture fails.
    fn failed_cells(&mut self) -> Vec<FailedCell>;
    /// Describes a group of the kept fracture.
    fn component(&mut self, group: Group, index: u32) -> Component;
    /// Forgets the fracture kept by the last analysis.
    fn end_fracture(&mut self);
    /// The entity that owns a voxel body.
    fn owner(&mut self, body: Handle) -> Handle;
    /// Clears the cells of a grid outside the kept fracture's retained group.
    fn retain(&mut self, grid: Handle) -> Result<(), Failure>;
    /// Replaces the physics body of a voxel body to give it another kind.
    fn change_kind(
        &mut self,
        entity: Handle,
        body: &Body,
        kind: Kind,
        pose: &Transform,
        motion: &Motion,
    ) -> Result<Replaced, Failure>;
    /// Takes back part of the impulse two shapes stopped each other with,
    /// when what one of them struck gave way: the newton seconds of `push`
    /// along `normal`, which points from the first to the second, push the
    /// first on along it and the second back. Neither body is sped up by
    /// more than its share by mass of the metres a second of `push`; a body
    /// that does not move takes nothing, and a shape whose body is gone is
    /// passed over.
    fn carry_on(&mut self, first: &ShapeRef, second: &ShapeRef, normal: Vec3, push: (f32, f32));
    /// Notes a body that is held in place as it is now, as what its
    /// structure is built like: what each part of it carries then is what
    /// the part is taken to bear with a margin. A body that was noted is
    /// left as it was.
    fn watch_structure(&mut self, body: &Body);
    /// Starts working out whether the structure of a noted body holds as
    /// the body is now, and returns the number to collect it under; none
    /// for a body that was not noted or whose work is in progress. The host
    /// may work on another thread while the scene goes on.
    fn start_structure(&mut self, body: &Body) -> Option<u64>;
    /// Collects the work started under `ticket`, waiting for it when it is
    /// still in progress. `body` is the body the work was started for, or
    /// none when it is gone or no longer held, and the work is dropped.
    /// Where a structure gave way is kept for
    /// [`Host::add_structure_breaks`].
    fn collect_structure(&mut self, ticket: u64, body: Option<&Body>) -> Settling;
    /// Hands the breaks kept of the structure of a grid to a stress field,
    /// which is made for the grid when the slot is the next one: the
    /// fracture of the field severs the structure there.
    fn add_structure_breaks(&mut self, slot: u32, grid: Handle) -> Result<(), Failure>;
    /// Hands the cracks the breaks kept of the structure of a grid start
    /// with to a stress field, as [`Host::add_structure_breaks`] hands the
    /// breaks, and goes on keeping the breaks: the fracture of the field
    /// cracks the structure where it is about to come apart.
    fn add_structure_cracks(&mut self, slot: u32, grid: Handle) -> Result<(), Failure>;
    /// Notes what rests on each of the noted bodies `bodies` after the step
    /// that just ran: the force of every body that touches it. What fell
    /// asleep on a body goes on pressing on it.
    fn note_structure_loads(&mut self, bodies: &[Body]);
    /// Whether what rests on a noted body differs by more than a little
    /// from what its structure was last worked on with.
    fn structure_load_changed(&mut self, body: &Body) -> bool;
    /// Starts working out whether a loose body breaks as it lands, as
    /// [`Host::start_structure`] does for a held one, and returns the number
    /// to collect it under with [`Host::collect_structure`]. With `landing`,
    /// the points of the frame of the body it lands on and how many times
    /// its weight it bears while it is stopped, the work is begun, with the
    /// body as it is now; without, the work begun before is gone on with.
    fn start_landing(&mut self, body: &Body, landing: Option<(&[Vec3], f32)>) -> Option<u64>;
    /// Forgets the work on the landing of a body.
    fn end_landing(&mut self, body: &Body);
    /// Destroys a voxel body's physics body and grid and clears its records.
    fn destroy_body(&mut self, entity: Handle, handle: Handle, body: &Body) -> Result<(), Failure>;
    /// Creates the grid, physics body and entity of a piece of the kept
    /// fracture.
    fn create_piece(&mut self, piece: &Piece) -> Result<Replaced, Failure>;
    /// Reports a split to the scene.
    fn split(&mut self, split: &Split);
}

/// The voxel bodies of a scene.
#[derive(Default)]
pub struct Bodies {
    /// The bodies.
    table: SlotMap<Body>,
    /// Bumped when a body is added or removed.
    revision: u64,
    /// Bumped when a body is added, removed or handed out to be changed.
    mutations: u64,
    /// The physics steps taken.
    physics_step: u64,
    /// The scratch list of bodies in index order.
    ordered: Vec<Handle>,
    /// The bodies whose colliders may be out of date: those added or handed
    /// out to be changed since the colliders were last synchronised.
    unchecked: Vec<Handle>,
    /// The scratch list of the grids the host reports as edited.
    edited: Vec<Handle>,
    /// The body of each grid by grid index, as of `grid_bodies_at`.
    grid_bodies: Vec<Handle>,
    /// The value of `mutations` the grid lookup was built at, plus one; zero
    /// before it is first built.
    grid_bodies_at: u64,
    /// The values of `mutations` and of the host's link revision the owners
    /// were last synchronised at.
    owners_at: Option<(u64, u64)>,
    /// What the latest destruction pass did.
    outcome: Outcome,
    /// The fractures being worked out, the ones started first in front.
    flights: std::collections::VecDeque<destruction::Flight>,
    /// The fractures of the slow lane being worked out, the ones started
    /// first in front.
    slow_flights: std::collections::VecDeque<destruction::Flight>,
    /// The hits on bodies that do not move whose fractures were being worked
    /// out, for the pass after those are applied.
    held_hits: Vec<destruction::HeldHit>,
    /// The holes that reached bodies whose fractures were being worked out,
    /// each with its body, for the pass after those are applied.
    held_holes: Vec<(Handle, Hole)>,
    /// The held bodies whose structures are followed, in the order they
    /// were first damaged.
    watches: Vec<structure::Watch>,
    /// The loose bodies that are looked at as they land, in the order they
    /// landed.
    landings: Vec<structure::Landing>,
    /// The bodies looked at as they landed, each with the step it was.
    landed: Vec<(Handle, u64)>,
}

/// What a destruction pass did.
#[derive(Debug, Default)]
pub struct Outcome {
    /// The counters of the pass.
    pub stats: Stats,
    /// The voxels the pass broke off.
    pub breaks: Vec<Break>,
}

impl Bodies {
    /// Creates an empty table.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a body and returns its handle.
    pub fn insert(&mut self, body: Body) -> Handle {
        self.revision += 1;
        self.mutations += 1;
        let handle = self.table.insert(body);
        self.unchecked.push(handle);
        handle
    }

    /// Removes a body and returns its state.
    pub fn remove(&mut self, handle: Handle) -> Option<Body> {
        let removed = self.table.remove(handle);
        if removed.is_some() {
            self.revision += 1;
            self.mutations += 1;
        }
        removed
    }

    /// The state of a body.
    pub fn get(&self, handle: Handle) -> Option<&Body> {
        self.table.get(handle)
    }

    /// The state of a body, mutably. The next step takes the body as changed:
    /// it checks its colliders and re-establishes the owners.
    pub fn get_mut(&mut self, handle: Handle) -> Option<&mut Body> {
        let body = self.table.get_mut(handle)?;
        self.mutations += 1;
        self.unchecked.push(handle);
        Some(body)
    }

    /// Whether a handle names a body.
    pub fn contains(&self, handle: Handle) -> bool {
        self.table.contains(handle)
    }

    /// The handles of the bodies in the table's order.
    pub fn handles(&self) -> &[Handle] {
        self.table.handles()
    }

    /// The revision of the table, which changes when a body is added or removed.
    pub const fn revision(&self) -> u64 {
        self.revision
    }

    /// The number of physics steps taken.
    pub const fn physics_step(&self) -> u64 {
        self.physics_step
    }

    /// The stats, splits and breaks of the latest destruction pass.
    pub fn outcome(&self) -> &Outcome {
        &self.outcome
    }

    /// Re-establishes the owner entity and component handles of every body.
    ///
    /// What it writes follows from the table and from the host's component
    /// links alone, so it is skipped while neither has changed since it last
    /// ran: a scene of bodies at rest pays nothing for it.
    fn synchronize_owners<H: Host>(&mut self, host: &mut H) {
        if self.owners_at == Some((self.mutations, host.link_revision())) {
            return;
        }
        for &handle in self.table.handles() {
            if let Some(body) = self.table.get(handle) {
                host.sync_owner(handle, body);
            }
        }
        self.owners_at = Some((self.mutations, host.link_revision()));
    }

    /// Brings the lookup of the body of each grid up to date with the table.
    fn map_grids(&mut self) {
        if self.grid_bodies_at == self.mutations + 1 {
            return;
        }
        self.grid_bodies.clear();
        for &handle in self.table.handles() {
            let Some(body) = self.table.get(handle).filter(|body| body.grid.is_valid()) else {
                continue;
            };
            let index = body.grid.index as usize;
            if self.grid_bodies.len() <= index {
                self.grid_bodies.resize(index + 1, Handle::default());
            }
            self.grid_bodies[index] = handle;
        }
        self.grid_bodies_at = self.mutations + 1;
    }

    /// Rebuilds the colliders of every body whose grid changed since they were
    /// last built, in index order.
    ///
    /// Only the bodies that can have changed are looked at: those added or
    /// handed out to be changed, and those whose grid the host reports as
    /// edited. A body at rest whose grid nobody touched costs nothing. The
    /// host is handed every body to rebuild at once, so that it may build
    /// the collision data of the hundreds of pieces of a blast side by side.
    fn synchronize_colliders<H: Host>(&mut self, host: &mut H) -> Result<(), Failure> {
        self.edited.clear();
        host.take_edited_grids(&mut self.edited);
        if !self.edited.is_empty() {
            self.map_grids();
            for grid in &self.edited {
                let body = self
                    .grid_bodies
                    .get(grid.index as usize)
                    .copied()
                    .unwrap_or_default();
                if self.table.get(body).is_some_and(|body| body.grid == *grid) {
                    self.unchecked.push(body);
                }
            }
        }
        self.ordered.clear();
        self.ordered.append(&mut self.unchecked);
        self.ordered
            .sort_unstable_by_key(|handle| (handle.index, handle.generation));
        self.ordered.dedup();
        let mut jobs: Vec<(Body, Collider, bool)> = Vec::new();
        let mut built: Vec<(usize, Handle, u64)> = Vec::new();
        let mut missing = None;
        for position in 0..self.ordered.len() {
            let Some(&handle) = self.ordered.get(position) else {
                continue;
            };
            let Some(&body) = self.table.get(handle) else {
                continue;
            };
            let changed = if body.collider_version == 0 {
                Vec::new()
            } else {
                host.cells_changed_since(body.grid, body.collider_version)
            };
            let Some(view) = host.grid_view(body.grid) else {
                missing = Some(position);
                break;
            };
            let version = view.version;
            if body.collider_version == version {
                continue;
            }
            let collider = if changed.is_empty() {
                colliders::build(&view)
            } else {
                colliders::build_changed(&view, changed)
            };
            let debris = body.fragment && colliders::is_debris(&view);
            jobs.push((body, collider, debris));
            built.push((position, handle, version));
        }
        let outcome = host.set_colliders(jobs);
        let done = match &outcome {
            Ok(()) => built.len(),
            Err((done, _)) => (*done).min(built.len()),
        };
        for &(_, handle, version) in &built[..done] {
            if let Some(stored) = self.table.get_mut(handle) {
                stored.collider_version = version;
            }
        }
        let failed = match outcome {
            Err((_, failure)) => Some((
                built
                    .get(done)
                    .map_or(self.ordered.len(), |&(position, _, _)| position),
                failure,
            )),
            Ok(()) => missing.map(|position| (position, Failure { message: None })),
        };
        if let Some((position, failure)) = failed {
            self.unchecked.extend_from_slice(&self.ordered[position..]);
            return Err(failure);
        }
        Ok(())
    }

    /// Takes a physics step: the transforms are resolved, the owners and
    /// colliders synchronised, the world stepped, the step's impacts turned into
    /// damage and the new colliders built, and the bodies' poses applied.
    pub fn step<H: Host>(&mut self, host: &mut H) -> Result<(), Failure> {
        host.resolve_transforms();
        self.synchronize_owners(host);
        {
            let _zone = Scope::begin("voxel colliders");
            self.synchronize_colliders(host)?;
        }
        host.step_physics()?;
        {
            let _zone = Scope::begin("voxel destruction");
            self.process_destruction(host)?;
        }
        {
            let _zone = Scope::begin("voxel colliders");
            self.synchronize_colliders(host)?;
        }
        host.apply_body_transforms()
    }
}
