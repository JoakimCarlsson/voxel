//! The voxel body calls: a table of bodies is named by a nonzero integer, never
//! a pointer, and the physics step that keeps the bodies whole runs in Rust,
//! asking the host to perform every step that touches an object it owns.
//!
//! Every pointer argument is to memory the caller owns, read or written during
//! the call and never kept. The table stays locked while a step runs, so a host
//! step must not call the table.

#![allow(
    unsafe_code,
    reason = "this module is where the caller's raw pointers become slices and references"
)]

use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::slice;
use std::sync::{Mutex, PoisonError};

use voxel_grid::{Dims, Material};
use voxel_math::{Transform, Vec3};
use voxel_scene::{
    Bodies, BodiesHost, Body, BodyKind, Break, Collider, Component, DestructionStats, FailedCell,
    Failure, GridView, Group, Handle, Impact, ImpactParams, Motion, Piece, Pose, Replaced,
    Settings, Split, Summary,
};

use super::audio_types::HandleC;
use super::registry::Registry;

/// Every table.
static TABLES: Registry<Mutex<Bodies>> = Registry::new();

/// Mirrors `VoxelBodyRecord`: the state of a voxel body.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct BodyC {
    /// The grid.
    pub grid: HandleC,
    /// The rigid body.
    pub rigid: HandleC,
    /// The static body.
    pub fixed: HandleC,
    /// 0 static, 1 dynamic, 2 kinematic.
    pub kind: u32,
    /// The anchor layer.
    pub anchor_below: i32,
    /// The grid version the colliders were built from.
    pub collider_version: u64,
    /// The physics step of the body's creation.
    pub created_step: u64,
}

const _: () = assert!(size_of::<BodyC>() == 48);

/// The kind a number names; static for an unknown one.
const fn kind_of(value: u32) -> BodyKind {
    match value {
        1 => BodyKind::Dynamic,
        2 => BodyKind::Kinematic,
        _ => BodyKind::Static,
    }
}

/// The number of a kind.
const fn number_of(kind: BodyKind) -> u32 {
    match kind {
        BodyKind::Static => 0,
        BodyKind::Dynamic => 1,
        BodyKind::Kinematic => 2,
    }
}

impl From<&BodyC> for Body {
    /// Reads a body from its C layout.
    fn from(value: &BodyC) -> Self {
        Self {
            grid: value.grid.into(),
            rigid: value.rigid.into(),
            fixed: value.fixed.into(),
            kind: kind_of(value.kind),
            anchor_below: value.anchor_below,
            collider_version: value.collider_version,
            created_step: value.created_step,
        }
    }
}

impl From<&Body> for BodyC {
    /// Writes a body to its C layout.
    fn from(value: &Body) -> Self {
        Self {
            grid: value.grid.into(),
            rigid: value.rigid.into(),
            fixed: value.fixed.into(),
            kind: number_of(value.kind),
            anchor_below: value.anchor_below,
            collider_version: value.collider_version,
            created_step: value.created_step,
        }
    }
}

/// Mirrors `VoxelBodyStats`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct StatsC {
    /// Impacts that did damage.
    pub impacts: u32,
    /// Cells that failed.
    pub failed_voxels: u32,
    /// Bodies created.
    pub bodies_created: u32,
}

/// Mirrors `VoxelBodyGrid`: a grid as the colliders are built from it.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct GridC {
    /// The extent.
    pub dims: Dims,
    /// The version of the cells.
    pub version: u64,
    /// The cells.
    pub cells: *const u8,
    /// Cells at `cells`.
    pub cell_count: usize,
    /// The palette.
    pub palette: *const Material,
    /// Entries at `palette`.
    pub palette_count: usize,
}

/// Mirrors `VoxelBodyCollider`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ColliderC {
    /// Half the size along each axis.
    pub half_extents: Vec3,
    /// The centre.
    pub center: Vec3,
    /// Density.
    pub density: f32,
    /// Friction.
    pub friction: f32,
    /// Restitution.
    pub restitution: f32,
    /// Rolling resistance.
    pub rolling_resistance: f32,
}

/// Mirrors `VoxelBodyIo`: what Rust and the host pass each other for one op.
#[repr(C)]
pub struct IoC {
    /// A body, grid or entity handle in.
    handle: HandleC,
    /// A second handle in: the entity, or the owner.
    entity: HandleC,
    /// The body in; the body out of `sync_owner`.
    body: BodyC,
    /// A kind in.
    kind: u32,
    /// A group in: 0 solid, 1 failed.
    group: u32,
    /// A group or slot index in.
    index: u32,
    /// A damage slot in.
    slot: u32,
    /// An anchor layer in.
    anchor_below: i32,
    /// A flag in or out.
    flag: u32,
    /// An impulse in.
    impulse: f32,
    /// A length of a physics step out.
    seconds: f32,
    /// A transform in.
    transform: Transform,
    /// A point in.
    point: Vec3,
    /// The parameters of an impact in.
    params: [f32; 3],
    /// Padding.
    padding: u32,
    /// Linear and angular velocity in or out.
    motion: [Vec3; 2],
    /// The physics step of a piece's creation in.
    created_step: u64,
    /// The settings out.
    settings: [f32; 4],
    /// What a fracture found, out.
    summary: Summary,
    /// A group of a fracture, out.
    component: Component,
    /// The handles of a body's new parts, out: rigid, fixed, grid, entity.
    parts: [HandleC; 4],
    /// A grid, out.
    grid: GridC,
    /// An array out of an op.
    items: *const c_void,
    /// Elements at `items`.
    item_count: usize,
    /// A split in.
    split: [HandleC; 3],
    /// Nonzero when the split keeps the source.
    retained: u32,
    /// Alignment of the struct.
    reserved: u32,
}

const _: () = {
    assert!(size_of::<IoC>() == 416);
    assert!(std::mem::offset_of!(IoC, summary) == 224);
    assert!(std::mem::offset_of!(IoC, parts) == 276);
    assert!(std::mem::offset_of!(IoC, items) == 368);
    assert!(size_of::<GridC>() == 56);
    assert!(size_of::<ColliderC>() == 40);
    assert!(size_of::<Impact>() == 72);
    assert!(size_of::<Break>() == 56);
    assert!(size_of::<FailedCell>() == 16);
    assert!(size_of::<Component>() == 32);
    assert!(size_of::<Summary>() == 20);
};

/// The steps Rust asks the host to perform.
#[repr(u32)]
#[derive(Clone, Copy)]
enum Op {
    /// Resolve the entities' transforms.
    ResolveTransforms = 0,
    /// Step the physics world.
    StepPhysics = 1,
    /// Apply the bodies' poses to their entities.
    ApplyBodyTransforms = 2,
    /// Re-establish the owner of a body.
    SyncOwner = 3,
    /// Describe a grid.
    GridView = 4,
    /// Replace the shapes of a body.
    SetColliders = 5,
    /// Read the destruction settings.
    Settings = 6,
    /// Read the step's impacts.
    Impacts = 7,
    /// Read the length of a step.
    FixedStep = 8,
    /// Read the pose of a body.
    Pose = 9,
    /// Start a destruction pass.
    BeginPass = 10,
    /// End a destruction pass.
    EndPass = 11,
    /// Add an impact to a stress field.
    AddDamage = 12,
    /// Analyze a stress field.
    Analyze = 13,
    /// Read the failed cells.
    FailedCells = 14,
    /// Describe a group of the fracture.
    Component = 15,
    /// Forget the fracture.
    EndFracture = 16,
    /// Read the owner of a body.
    Owner = 17,
    /// Clear the cells outside the retained group.
    Retain = 18,
    /// Give a body another kind.
    ChangeKind = 19,
    /// Destroy a body.
    DestroyBody = 20,
    /// Make a body of a piece.
    CreatePiece = 21,
    /// Report a split.
    Split = 22,
}

/// The call that performs one op; returns nonzero when it failed.
type PerformC = unsafe extern "C" fn(user: *mut c_void, op: u32, io: *mut IoC) -> i32;

/// The host as C++ lays it out; mirrors `VoxelBodyHost`.
#[repr(C)]
pub struct HostC {
    /// Passed back to every call.
    user: *mut c_void,
    /// Performs one op.
    perform: PerformC,
}

/// The status of a call that finished.
const STATUS_OK: i32 = 0;

/// The status of a call that stopped on a failure the host keeps.
const STATUS_FAILED: i32 = 1;

/// The status of a call that panicked.
const STATUS_PANIC: i32 = 0xFF00;

/// The host behind its callback.
struct Callback<'a> {
    /// The callback table.
    host: &'a HostC,
}

/// A zero handle.
const NONE: HandleC = HandleC {
    index: 0,
    generation: 0,
};

impl Callback<'_> {
    /// An empty io.
    fn io() -> IoC {
        let zero = Vec3::ZERO;
        IoC {
            handle: NONE,
            entity: NONE,
            body: BodyC::from(&Body {
                grid: Handle::default(),
                rigid: Handle::default(),
                fixed: Handle::default(),
                kind: BodyKind::Static,
                anchor_below: 0,
                collider_version: 0,
                created_step: 0,
            }),
            kind: 0,
            group: 0,
            index: 0,
            slot: 0,
            anchor_below: 0,
            flag: 0,
            impulse: 0.0,
            seconds: 0.0,
            transform: Transform::IDENTITY,
            point: zero,
            params: [0.0; 3],
            padding: 0,
            motion: [zero, zero],
            created_step: 0,
            settings: [0.0; 4],
            summary: Summary {
                failed_voxels: 0,
                solid_count: 0,
                failed_count: 0,
                retained: -1,
                failed_mass: 0.0,
            },
            component: Component {
                min: [0; 3],
                max: [0; 3],
                anchored: 0,
                cell_count: 0,
            },
            parts: [NONE; 4],
            grid: GridC {
                dims: Dims { x: 0, y: 0, z: 0 },
                version: 0,
                cells: std::ptr::null(),
                cell_count: 0,
                palette: std::ptr::null(),
                palette_count: 0,
            },
            items: std::ptr::null(),
            item_count: 0,
            split: [NONE; 3],
            retained: 0,
            reserved: 0,
        }
    }

    /// Performs an op.
    fn perform(&mut self, op: Op, io: &mut IoC) -> Result<(), Failure> {
        // SAFETY: the caller of the entry point guarantees the callback may be
        // called with its `user` pointer and a valid io for the call.
        let failed = unsafe { (self.host.perform)(self.host.user, op as u32, io) };
        if failed == 0 {
            Ok(())
        } else {
            Err(Failure { message: None })
        }
    }

    /// Performs an op and returns its io. A failure unwinds the call, so that the
    /// caller rethrows the exception the host kept.
    fn run(&mut self, op: Op, prepare: impl FnOnce(&mut IoC)) -> IoC {
        let mut io = Self::io();
        prepare(&mut io);
        if self.perform(op, &mut io).is_err() {
            std::panic::resume_unwind(Box::new(()));
        }
        io
    }

    /// The elements the host left at `items`.
    fn items<T: Copy>(io: &IoC) -> Vec<T> {
        if io.items.is_null() || io.item_count == 0 {
            return Vec::new();
        }
        // SAFETY: the host leaves `item_count` initialised elements of the
        // type the op names at `items`, valid until its next callback.
        unsafe { slice::from_raw_parts(io.items.cast::<T>(), io.item_count) }.to_vec()
    }
}

/// The parts a host reports for a body, as handles.
fn parts_of(io: &IoC) -> Replaced {
    Replaced {
        rigid: io.parts[0].into(),
        fixed: io.parts[1].into(),
        grid: io.parts[2].into(),
        entity: io.parts[3].into(),
    }
}

/// A group's number.
const fn group_number(group: Group) -> u32 {
    match group {
        Group::Solid => 0,
        Group::Failed => 1,
    }
}

impl BodiesHost for Callback<'_> {
    /// Resolves the entities' transforms.
    fn resolve_transforms(&mut self) {
        self.run(Op::ResolveTransforms, |_| ());
    }

    /// Steps the physics world.
    fn step_physics(&mut self) -> Result<(), Failure> {
        let mut io = Self::io();
        self.perform(Op::StepPhysics, &mut io)
    }

    /// Applies the bodies' poses.
    fn apply_body_transforms(&mut self) -> Result<(), Failure> {
        let mut io = Self::io();
        self.perform(Op::ApplyBodyTransforms, &mut io)
    }

    /// Re-establishes the owner of a body.
    fn sync_owner(&mut self, handle: Handle, body: &Body) {
        self.run(Op::SyncOwner, |io| {
            io.handle = handle.into();
            io.body = body.into();
        });
    }

    /// Describes a grid.
    fn grid_view(&mut self, grid: Handle) -> Option<GridView<'_>> {
        let io = self.run(Op::GridView, |io| io.handle = grid.into());
        if io.flag == 0 {
            return None;
        }
        let grid = io.grid;
        // SAFETY: the host leaves the cells and the palette of the grid at the
        // pointers it wrote, valid until its next callback.
        let (cells, palette) = unsafe {
            (
                if grid.cells.is_null() {
                    &[][..]
                } else {
                    slice::from_raw_parts(grid.cells, grid.cell_count)
                },
                if grid.palette.is_null() {
                    &[][..]
                } else {
                    slice::from_raw_parts(grid.palette, grid.palette_count)
                },
            )
        };
        Some(GridView {
            dims: grid.dims,
            version: grid.version,
            cells,
            palette,
        })
    }

    /// Replaces the shapes of a body.
    fn set_colliders(&mut self, body: &Body, boxes: &[Collider]) -> Result<(), Failure> {
        let wire: Vec<ColliderC> = boxes
            .iter()
            .map(|item| ColliderC {
                half_extents: item.half_extents,
                center: item.center,
                density: item.density,
                friction: item.friction,
                restitution: item.restitution,
                rolling_resistance: item.rolling_resistance,
            })
            .collect();
        let mut io = Self::io();
        io.body = body.into();
        io.items = wire.as_ptr().cast();
        io.item_count = wire.len();
        self.perform(Op::SetColliders, &mut io)
    }

    /// Reads the destruction settings.
    fn settings(&mut self) -> Settings {
        let io = self.run(Op::Settings, |_| ());
        Settings {
            enabled: io.flag != 0,
            minimum_impact_speed: io.settings[0],
            stress_falloff_radius: io.settings[1],
            maximum_damage_radius: io.settings[2],
        }
    }

    /// Reads the step's impacts.
    fn impacts(&mut self) -> Vec<Impact> {
        let io = self.run(Op::Impacts, |_| ());
        Self::items(&io)
    }

    /// Reads the length of a step.
    fn fixed_step_seconds(&mut self) -> f32 {
        self.run(Op::FixedStep, |_| ()).seconds
    }

    /// Reads the pose of a body.
    fn pose(&mut self, body: &Body) -> Pose {
        let io = self.run(Op::Pose, |io| io.body = body.into());
        Pose {
            transform: io.transform,
            motion: Motion {
                linear: io.motion[0],
                angular: io.motion[1],
            },
        }
    }

    /// Starts a destruction pass.
    fn begin_pass(&mut self) {
        self.run(Op::BeginPass, |_| ());
    }

    /// Ends a destruction pass.
    fn end_pass(&mut self) {
        self.run(Op::EndPass, |_| ());
    }

    /// Adds an impact to a stress field.
    fn add_damage(
        &mut self,
        slot: u32,
        grid: Handle,
        pose: &Transform,
        point: Vec3,
        impulse: f32,
        params: &ImpactParams,
    ) -> Result<(), Failure> {
        let mut io = Self::io();
        io.slot = slot;
        io.handle = grid.into();
        io.transform = *pose;
        io.point = point;
        io.impulse = impulse;
        io.params = [
            params.radius,
            params.falloff_radius,
            params.fixed_step_seconds,
        ];
        self.perform(Op::AddDamage, &mut io)
    }

    /// Analyzes a stress field.
    fn analyze(
        &mut self,
        slot: u32,
        grid: Handle,
        anchor_below: i32,
        dynamic: bool,
    ) -> Result<Option<Summary>, Failure> {
        let mut io = Self::io();
        io.slot = slot;
        io.handle = grid.into();
        io.anchor_below = anchor_below;
        io.flag = u32::from(dynamic);
        self.perform(Op::Analyze, &mut io)?;
        Ok((io.flag != 0).then_some(io.summary))
    }

    /// Reads the failed cells.
    fn failed_cells(&mut self) -> Vec<FailedCell> {
        let io = self.run(Op::FailedCells, |_| ());
        Self::items(&io)
    }

    /// Describes a group of the fracture.
    fn component(&mut self, group: Group, index: u32) -> Component {
        self.run(Op::Component, |io| {
            io.group = group_number(group);
            io.index = index;
        })
        .component
    }

    /// Forgets the fracture.
    fn end_fracture(&mut self) {
        self.run(Op::EndFracture, |_| ());
    }

    /// Reads the owner of a body.
    fn owner(&mut self, body: Handle) -> Handle {
        self.run(Op::Owner, |io| io.handle = body.into())
            .entity
            .into()
    }

    /// Clears the cells outside the retained group.
    fn retain(&mut self, grid: Handle) -> Result<(), Failure> {
        let mut io = Self::io();
        io.handle = grid.into();
        self.perform(Op::Retain, &mut io)
    }

    /// Gives a body another kind.
    fn change_kind(
        &mut self,
        entity: Handle,
        body: &Body,
        kind: BodyKind,
        pose: &Transform,
        motion: &Motion,
    ) -> Result<Replaced, Failure> {
        let mut io = Self::io();
        io.entity = entity.into();
        io.body = body.into();
        io.kind = number_of(kind);
        io.transform = *pose;
        io.motion = [motion.linear, motion.angular];
        self.perform(Op::ChangeKind, &mut io)?;
        Ok(parts_of(&io))
    }

    /// Destroys a body.
    fn destroy_body(&mut self, entity: Handle, handle: Handle, body: &Body) -> Result<(), Failure> {
        let mut io = Self::io();
        io.entity = entity.into();
        io.handle = handle.into();
        io.body = body.into();
        self.perform(Op::DestroyBody, &mut io)
    }

    /// Makes a body of a piece.
    fn create_piece(&mut self, piece: &Piece) -> Result<Replaced, Failure> {
        let mut io = Self::io();
        io.entity = piece.source.into();
        io.group = group_number(piece.group);
        io.index = piece.index;
        io.kind = number_of(piece.kind);
        io.anchor_below = piece.anchor_below;
        io.transform = piece.transform;
        io.motion = [piece.motion.linear, piece.motion.angular];
        io.handle = piece.body.into();
        io.created_step = piece.created_step;
        self.perform(Op::CreatePiece, &mut io)?;
        Ok(parts_of(&io))
    }

    /// Reports a split.
    fn split(&mut self, split: &Split) {
        self.run(Op::Split, |io| {
            io.split = [split.source.into(), split.piece.into(), split.body.into()];
            io.retained = u32::from(split.retained_source != 0);
        });
    }
}

/// Runs `action` on the table a token names; `fallback` when there is none or
/// the action panics.
fn with_table<R>(token: u64, fallback: R, action: impl FnOnce(&mut Bodies) -> R) -> R {
    let Some(entry) = TABLES.get(token) else {
        return fallback;
    };
    let mut table = entry.lock().unwrap_or_else(PoisonError::into_inner);
    catch_unwind(AssertUnwindSafe(|| action(&mut table))).unwrap_or(fallback)
}

/// Creates a table and returns its token; zero on failure.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_bodies_create() -> u64 {
    catch_unwind(|| TABLES.insert(Mutex::new(Bodies::new()))).unwrap_or(0)
}

/// Destroys a table.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_bodies_destroy(table: u64) {
    TABLES.remove(table);
}

/// Adds a body and writes its handle.
///
/// # Safety
///
/// `body` must be valid for reads of one body and `handle` for writes of one
/// handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_bodies_insert(
    table: u64,
    body: *const BodyC,
    handle: *mut HandleC,
) -> u32 {
    // SAFETY: guaranteed by the caller.
    let (Some(body), Some(handle)) = (unsafe { body.as_ref() }, unsafe { handle.as_mut() }) else {
        return 0;
    };
    with_table(table, 0, |bodies| {
        *handle = bodies.insert(Body::from(body)).into();
        1
    })
}

/// Removes a body and writes its state; nonzero when it was there.
///
/// # Safety
///
/// `body` must be null or valid for writes of one body.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_bodies_remove(table: u64, handle: HandleC, body: *mut BodyC) -> u32 {
    with_table(table, 0, |bodies| {
        let Some(removed) = bodies.remove(handle.into()) else {
            return 0;
        };
        // SAFETY: guaranteed by the caller.
        if let Some(target) = unsafe { body.as_mut() } {
            *target = BodyC::from(&removed);
        }
        1
    })
}

/// Writes the state of a body; nonzero when it is there.
///
/// # Safety
///
/// `body` must be valid for writes of one body.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_bodies_get(table: u64, handle: HandleC, body: *mut BodyC) -> u32 {
    // SAFETY: guaranteed by the caller.
    let Some(target) = (unsafe { body.as_mut() }) else {
        return 0;
    };
    with_table(table, 0, |bodies| {
        let Some(found) = bodies.get(handle.into()) else {
            return 0;
        };
        *target = BodyC::from(found);
        1
    })
}

/// Writes the handles of the bodies in the table's order and returns how many
/// there are.
///
/// # Safety
///
/// `handles` must be valid for writes of `capacity` handles.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_bodies_handles(
    table: u64,
    handles: *mut HandleC,
    capacity: usize,
) -> usize {
    with_table(table, 0, |bodies| {
        let all = bodies.handles();
        if !handles.is_null() {
            // SAFETY: guaranteed by the caller.
            let target = unsafe { slice::from_raw_parts_mut(handles, capacity) };
            for (slot, handle) in target.iter_mut().zip(all) {
                *slot = (*handle).into();
            }
        }
        all.len()
    })
}

/// The revision of the table, which changes when a body is added or removed.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_bodies_revision(table: u64) -> u64 {
    with_table(table, 0, |bodies| bodies.revision())
}

/// The number of physics steps taken.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_bodies_physics_step(table: u64) -> u64 {
    with_table(table, 0, |bodies| bodies.physics_step())
}

/// Writes the counters of the latest destruction pass.
///
/// # Safety
///
/// `stats` must be valid for writes of one value.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_bodies_stats(table: u64, stats: *mut StatsC) {
    // SAFETY: guaranteed by the caller.
    let Some(target) = (unsafe { stats.as_mut() }) else {
        return;
    };
    with_table(table, (), |bodies| {
        let DestructionStats {
            impacts,
            failed_voxels,
            bodies_created,
        } = bodies.outcome().stats;
        *target = StatsC {
            impacts,
            failed_voxels,
            bodies_created,
        };
    });
}

/// Writes the voxels the latest destruction pass broke off, as many as fit, and
/// returns how many there were.
///
/// # Safety
///
/// `breaks` must be valid for writes of `capacity` values.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_bodies_breaks(
    table: u64,
    breaks: *mut Break,
    capacity: usize,
) -> usize {
    with_table(table, 0, |bodies| {
        let all = &bodies.outcome().breaks;
        if !breaks.is_null() {
            // SAFETY: guaranteed by the caller.
            let target = unsafe { slice::from_raw_parts_mut(breaks, capacity) };
            for (slot, item) in target.iter_mut().zip(all) {
                *slot = *item;
            }
        }
        all.len()
    })
}

/// Takes a physics step: synchronises the bodies, steps the world, turns the
/// impacts into damage and applies the poses.
///
/// # Safety
///
/// `host` must be null or point to a [`HostC`] whose callback may be called with
/// its `user` pointer for the duration of the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_bodies_step(table: u64, host: *const HostC) -> i32 {
    // SAFETY: guaranteed by the caller.
    let Some(host) = (unsafe { host.as_ref() }) else {
        return STATUS_PANIC;
    };
    let Some(entry) = TABLES.get(table) else {
        return STATUS_PANIC;
    };
    let mut bodies = entry.lock().unwrap_or_else(PoisonError::into_inner);
    catch_unwind(AssertUnwindSafe(|| {
        let mut callback = Callback { host };
        match bodies.step(&mut callback) {
            Ok(()) => STATUS_OK,
            Err(_) => STATUS_FAILED,
        }
    }))
    .unwrap_or(STATUS_PANIC)
}
