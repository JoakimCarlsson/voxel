//! The physics world calls: a world is named by a nonzero integer, never a
//! pointer, and the bodies, broadphase, contacts, solver and islands stay in
//! Rust.
//!
//! Every pointer argument is to memory the caller owns, read or written during
//! the call and never kept. A fallible call returns a status: zero for success,
//! otherwise the exception class in the high byte (1 `std::out_of_range`, 2
//! `std::invalid_argument`) and the cause in the low byte; the classes 0xFF and
//! above are caller bugs or internal failures. Lists come back through
//! caller-sized buffers: the return value is the full count, and the caller
//! calls again with a larger buffer when it is more than the capacity.
//!
//! The caller mirrors the state of every body. An edit of a body writes the
//! body's new state to the `state` pointer when it is not null. A call that
//! can change other bodies (a step or a spatial query) leaves their handles and
//! states to be collected with `voxel_physics_collect_changed` and read with
//! the `read_changed` calls.

#![allow(
    unsafe_code,
    reason = "this module is where the caller's raw pointers become slices and references"
)]

use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::slice;
use std::sync::{Arc, Mutex, PoisonError};

use voxel_math::{Quat, Transform, Vec3};
use voxel_physics::World;
use voxel_physics::body::{self, Rigid, RigidHandle, RigidState, Static, StaticHandle};
use voxel_physics::collision::{ray_cast, shape_cast};
use voxel_physics::profile::Hook;

use super::audio_types::HandleC;
use super::physics_types::{
    BoxC, EventC, ImpactC, OverlapContactC, OverlapQueryC, RayHitC, RayQueryC,
    STATIC_FLAG_KINEMATIC, STATIC_FLAG_SIMULATED, SettingsC, ShapeCastHitC, ShapeCastQueryC,
    StaticStateC, StatsC, rigid_handle, rigid_handle_c, static_handle, static_handle_c,
};
use super::registry::Registry;

/// The call succeeded.
const STATUS_OK: i32 = 0;

/// The handle does not refer to a live body: `std::out_of_range`, "Handle does
/// not refer to a live object".
const STATUS_STALE_HANDLE: i32 = 0x0101;

/// The shape index is outside the body: `std::out_of_range`, "Shape index is
/// outside the body".
const STATUS_SHAPE_INDEX: i32 = 0x0102;

/// The mass is not positive: `std::invalid_argument`, "Rigid body mass must be
/// positive".
const STATUS_MASS: i32 = 0x0201;

/// The call panicked and did nothing.
const STATUS_PANIC: i32 = 0xFF00;

/// The token names no live world.
const STATUS_NO_WORLD: i32 = 0xFF01;

/// A required pointer argument was null.
const STATUS_NULL_ARGUMENT: i32 = 0xFF02;

/// A world and what its latest calls left to read.
struct Entry {
    /// The simulation.
    world: World,
    /// The rigid bodies the latest `collect_changed` took.
    changed_rigid: Vec<RigidHandle>,
    /// The static bodies the latest `collect_changed` took.
    changed_static: Vec<StaticHandle>,
}

/// Every world.
static WORLDS: Registry<Mutex<Entry>> = Registry::new();

/// Runs `action` on the world a token names; `fallback` when there is none or
/// the action panics.
fn with_entry<R>(token: u64, fallback: R, action: impl FnOnce(&mut Entry) -> R) -> R {
    let Some(entry) = WORLDS.get(token) else {
        return fallback;
    };
    let mut entry = entry.lock().unwrap_or_else(PoisonError::into_inner);
    catch_unwind(AssertUnwindSafe(|| action(&mut entry))).unwrap_or(fallback)
}

/// Runs `action` on the world a token names and returns its status; the panic
/// status when the action panics and the no-world status when there is none.
fn with_status(token: u64, action: impl FnOnce(&mut Entry) -> i32) -> i32 {
    let Some(entry) = WORLDS.get(token) else {
        return STATUS_NO_WORLD;
    };
    let mut entry = entry.lock().unwrap_or_else(PoisonError::into_inner);
    catch_unwind(AssertUnwindSafe(|| action(&mut entry))).unwrap_or(STATUS_PANIC)
}

/// The value a pointer names; `None` for null.
///
/// # Safety
///
/// A non-null `pointer` must be valid for reads of one `T`.
unsafe fn read<T: Copy>(pointer: *const T) -> Option<T> {
    // SAFETY: guaranteed by the caller.
    unsafe { pointer.as_ref() }.copied()
}

/// Writes a value through a pointer unless it is null.
///
/// # Safety
///
/// A non-null `pointer` must be valid for writes of one `T`.
unsafe fn write<T>(pointer: *mut T, value: T) {
    // SAFETY: guaranteed by the caller.
    if let Some(target) = unsafe { pointer.as_mut() } {
        *target = value;
    }
}

/// Copies as much of `source` as fits into a caller buffer and returns the full
/// length.
///
/// # Safety
///
/// When `capacity` is not zero, `target` must be valid for writes of `capacity`
/// values.
unsafe fn write_items<T: Copy>(source: &[T], target: *mut T, capacity: usize) -> usize {
    let copied = source.len().min(capacity);
    if copied > 0 && !target.is_null() {
        // SAFETY: guaranteed by the caller.
        let out = unsafe { slice::from_raw_parts_mut(target, copied) };
        out.copy_from_slice(source.get(..copied).unwrap_or_default());
    }
    source.len()
}

/// Mirrors `VoxelPhysicsProfileHook`: how Rust tells the C++ profiler about the
/// worker threads and the zones of a step. Each returns after finishing; none
/// unwinds.
#[repr(C)]
pub struct ProfileHookC {
    /// Passed back to every callback.
    user: *mut c_void,
    /// A worker thread started; takes the index it runs jobs under.
    worker_started: Option<unsafe extern "C" fn(*mut c_void, u32)>,
    /// Opens a zone on the calling thread; takes the zone id.
    zone_begin: Option<unsafe extern "C" fn(*mut c_void, u32)>,
    /// Closes the innermost zone the calling thread opened.
    zone_end: Option<unsafe extern "C" fn(*mut c_void)>,
}

/// The profile callbacks with the user pointer held as an address, so they can
/// be sent between threads; the C++ side promises the user object outlives the
/// world.
#[derive(Clone, Copy, Debug)]
struct ForeignHook {
    /// The user object's address.
    user: usize,
    /// A worker thread started.
    worker_started: Option<unsafe extern "C" fn(*mut c_void, u32)>,
    /// Opens a zone.
    zone_begin: Option<unsafe extern "C" fn(*mut c_void, u32)>,
    /// Closes a zone.
    zone_end: Option<unsafe extern "C" fn(*mut c_void)>,
}

impl Hook for ForeignHook {
    /// Tells the C++ side a worker thread started.
    fn worker_started(&self, index: u32) {
        if let Some(callback) = self.worker_started {
            // SAFETY: the callback is the C++ side's and takes plain values.
            unsafe { callback(self.user as *mut c_void, index) };
        }
    }

    /// Opens a zone on the C++ side.
    fn zone_begin(&self, zone: u32) {
        if let Some(callback) = self.zone_begin {
            // SAFETY: the callback is the C++ side's and takes plain values.
            unsafe { callback(self.user as *mut c_void, zone) };
        }
    }

    /// Closes a zone on the C++ side.
    fn zone_end(&self) {
        if let Some(callback) = self.zone_end {
            // SAFETY: the callback is the C++ side's and takes plain values.
            unsafe { callback(self.user as *mut c_void) };
        }
    }
}

/// The status of a refused body operation.
const fn body_status(error: body::Error) -> i32 {
    match error {
        body::Error::ShapeIndexOutOfRange => STATUS_SHAPE_INDEX,
        body::Error::MassNotPositive => STATUS_MASS,
    }
}

/// Reads the state of a static body as one plain record.
fn static_state_of(body: &Static) -> StaticStateC {
    let mut flags = 0;
    if body.simulated() {
        flags |= STATIC_FLAG_SIMULATED;
    }
    if body.kinematic() {
        flags |= STATIC_FLAG_KINEMATIC;
    }
    StaticStateC {
        transform: *body.transform(),
        rotation: body.rotation(),
        linear_velocity: body.linear_velocity(),
        angular_velocity: body.angular_velocity(),
        flags,
    }
}

/// Applies an edit to a live rigid body and writes the body's new state to
/// `state`. A refused edit leaves `state` untouched.
///
/// # Safety
///
/// `state` must be null or valid for writes of one `RigidState`.
unsafe fn edit_rigid(
    world: u64,
    handle: HandleC,
    state: *mut RigidState,
    edit: impl FnOnce(&mut Rigid) -> Result<(), body::Error>,
) -> i32 {
    with_status(world, |entry| {
        let handle = rigid_handle(handle);
        if !entry.world.has_rigid_body(handle) {
            return STATUS_STALE_HANDLE;
        }
        let body = entry.world.rigid_body_mut(handle);
        if let Err(error) = edit(body) {
            return body_status(error);
        }
        // SAFETY: the caller guarantees `state`.
        unsafe { write(state, body.state()) };
        STATUS_OK
    })
}

/// Applies an edit that cannot be refused to a live rigid body.
///
/// # Safety
///
/// `state` must be null or valid for writes of one `RigidState`.
unsafe fn tweak_rigid(
    world: u64,
    handle: HandleC,
    state: *mut RigidState,
    edit: impl FnOnce(&mut Rigid),
) -> i32 {
    // SAFETY: guaranteed by the caller.
    unsafe {
        edit_rigid(world, handle, state, |body| {
            edit(body);
            Ok(())
        })
    }
}

/// Applies an edit to a live static body and writes the body's new state to
/// `state`. A refused edit leaves `state` untouched.
///
/// # Safety
///
/// `state` must be null or valid for writes of one `StaticStateC`.
unsafe fn edit_static(
    world: u64,
    handle: HandleC,
    state: *mut StaticStateC,
    edit: impl FnOnce(&mut Static) -> Result<(), body::Error>,
) -> i32 {
    with_status(world, |entry| {
        let handle = static_handle(handle);
        if !entry.world.has_static_body(handle) {
            return STATUS_STALE_HANDLE;
        }
        let body = entry.world.static_body_mut(handle);
        if let Err(error) = edit(body) {
            return body_status(error);
        }
        // SAFETY: the caller guarantees `state`.
        unsafe { write(state, static_state_of(body)) };
        STATUS_OK
    })
}

/// Applies an edit that cannot be refused to a live static body.
///
/// # Safety
///
/// `state` must be null or valid for writes of one `StaticStateC`.
unsafe fn tweak_static(
    world: u64,
    handle: HandleC,
    state: *mut StaticStateC,
    edit: impl FnOnce(&mut Static),
) -> i32 {
    // SAFETY: guaranteed by the caller.
    unsafe {
        edit_static(world, handle, state, |body| {
            edit(body);
            Ok(())
        })
    }
}

/// Creates an empty world with the default settings and returns its token.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_physics_world_create() -> u64 {
    catch_unwind(|| {
        WORLDS.insert(Mutex::new(Entry {
            world: World::new(),
            changed_rigid: Vec::new(),
            changed_static: Vec::new(),
        }))
    })
    .unwrap_or(0)
}

/// Destroys a world and its bodies.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_physics_world_destroy(world: u64) {
    WORLDS.remove(world);
}

/// Installs the profiler callbacks of a world, or removes them when `hook` is
/// null. The worker pool is recreated with them on the next step.
///
/// # Safety
///
/// `hook` must be null or point to a valid `ProfileHookC` whose user object
/// outlives the world.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_set_profile_hook(
    world: u64,
    hook: *const ProfileHookC,
) -> i32 {
    // SAFETY: the caller guarantees `hook`.
    let foreign = unsafe { hook.as_ref() }.map(|hook| {
        Arc::new(ForeignHook {
            user: hook.user as usize,
            worker_started: hook.worker_started,
            zone_begin: hook.zone_begin,
            zone_end: hook.zone_end,
        }) as Arc<dyn Hook>
    });
    with_status(world, |entry| {
        entry.world.set_hook(foreign);
        STATUS_OK
    })
}

/// Creates a rigid body and writes its handle and initial state.
///
/// # Safety
///
/// `handle` must be valid for writes of one `HandleC`, and `state` null or
/// valid for writes of one `RigidState`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_create_rigid(
    world: u64,
    handle: *mut HandleC,
    state: *mut RigidState,
) -> i32 {
    with_status(world, |entry| {
        let created = entry.world.create_rigid_body();
        // SAFETY: the caller guarantees both pointers.
        unsafe {
            write(handle, rigid_handle_c(created));
            if let Some(initial) = entry.world.rigid_state(created) {
                write(state, initial);
            }
        }
        STATUS_OK
    })
}

/// Destroys a rigid body together with its contacts.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_physics_destroy_rigid(world: u64, handle: HandleC) -> i32 {
    with_status(world, |entry| {
        match entry.world.destroy_rigid_body(rigid_handle(handle)) {
            Ok(()) => STATUS_OK,
            Err(_) => STATUS_STALE_HANDLE,
        }
    })
}

/// Tells whether a handle refers to a live rigid body; zero or one.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_physics_has_rigid(world: u64, handle: HandleC) -> u32 {
    with_entry(world, 0, |entry| {
        u32::from(entry.world.has_rigid_body(rigid_handle(handle)))
    })
}

/// Lists the live rigid bodies in the order the world keeps them and returns
/// the full count.
///
/// # Safety
///
/// `handles` must be valid for writes of `capacity` values when `capacity` is
/// not zero.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_rigid_handles(
    world: u64,
    handles: *mut HandleC,
    capacity: usize,
) -> usize {
    with_entry(world, 0, |entry| {
        let listed: Vec<HandleC> = entry
            .world
            .rigid_bodies()
            .iter()
            .map(|handle| rigid_handle_c(*handle))
            .collect();
        // SAFETY: the caller guarantees `handles`.
        unsafe { write_items(&listed, handles, capacity) }
    })
}

/// Reads the state of a rigid body.
///
/// # Safety
///
/// `state` must be valid for writes of one `RigidState`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_rigid_state(
    world: u64,
    handle: HandleC,
    state: *mut RigidState,
) -> i32 {
    with_status(world, |entry| {
        match entry.world.rigid_state(rigid_handle(handle)) {
            Some(current) => {
                // SAFETY: the caller guarantees `state`.
                unsafe { write(state, current) };
                STATUS_OK
            }
            None => STATUS_STALE_HANDLE,
        }
    })
}

/// Adds a box to a rigid body, raising its half extents to the minimum, and
/// wakes the body. Writes the index of the new shape and the box as stored.
///
/// # Safety
///
/// `shape` must be valid for reads of one `BoxC`; `state`, `index` and `stored`
/// must each be null or valid for writes of one value.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_rigid_add_box(
    world: u64,
    handle: HandleC,
    shape: *const BoxC,
    state: *mut RigidState,
    index: *mut u32,
    stored: *mut BoxC,
) -> i32 {
    // SAFETY: the caller guarantees `shape`.
    let Some(shape) = (unsafe { read(shape) }) else {
        return STATUS_NULL_ARGUMENT;
    };
    let mut added = None;
    // SAFETY: the caller guarantees `state`.
    let status = unsafe {
        tweak_rigid(world, handle, state, |body| {
            let position = body.add_box(&shape.into());
            added = body
                .boxes()
                .get(position as usize)
                .map(|kept| (position, *kept));
        })
    };
    if let Some((position, kept)) = added {
        // SAFETY: the caller guarantees `index` and `stored`.
        unsafe {
            write(index, position);
            write(stored, BoxC::from(kept));
        }
    }
    status
}

/// Removes a shape of a rigid body and wakes the body.
///
/// # Safety
///
/// `state` must be null or valid for writes of one `RigidState`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_rigid_remove_shape(
    world: u64,
    handle: HandleC,
    index: u32,
    state: *mut RigidState,
) -> i32 {
    // SAFETY: guaranteed by the caller.
    unsafe { edit_rigid(world, handle, state, |body| body.remove_shape(index)) }
}

/// Removes every shape of a rigid body and wakes the body.
///
/// # Safety
///
/// `state` must be null or valid for writes of one `RigidState`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_rigid_clear_shapes(
    world: u64,
    handle: HandleC,
    state: *mut RigidState,
) -> i32 {
    // SAFETY: guaranteed by the caller.
    unsafe { tweak_rigid(world, handle, state, Rigid::clear_shapes) }
}

/// Sets the pose of a rigid body, orthonormalising the basis, and wakes it.
///
/// # Safety
///
/// `transform` must be valid for reads of one `Transform`, and `state` null or
/// valid for writes of one `RigidState`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_rigid_set_transform(
    world: u64,
    handle: HandleC,
    transform: *const Transform,
    state: *mut RigidState,
) -> i32 {
    // SAFETY: the caller guarantees `transform`.
    let Some(transform) = (unsafe { read(transform) }) else {
        return STATUS_NULL_ARGUMENT;
    };
    // SAFETY: the caller guarantees `state`.
    unsafe { tweak_rigid(world, handle, state, |body| body.set_transform(&transform)) }
}

/// Sets the position of a rigid body and wakes it.
///
/// # Safety
///
/// `position` must be valid for reads of one `Vec3`, and `state` null or valid
/// for writes of one `RigidState`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_rigid_set_position(
    world: u64,
    handle: HandleC,
    position: *const Vec3,
    state: *mut RigidState,
) -> i32 {
    // SAFETY: the caller guarantees `position`.
    let Some(position) = (unsafe { read(position) }) else {
        return STATUS_NULL_ARGUMENT;
    };
    // SAFETY: the caller guarantees `state`.
    unsafe { tweak_rigid(world, handle, state, |body| body.set_position(position)) }
}

/// Sets the orientation of a rigid body, normalised, and wakes it.
///
/// # Safety
///
/// `rotation` must be valid for reads of one `Quat`, and `state` null or valid
/// for writes of one `RigidState`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_rigid_set_rotation(
    world: u64,
    handle: HandleC,
    rotation: *const Quat,
    state: *mut RigidState,
) -> i32 {
    // SAFETY: the caller guarantees `rotation`.
    let Some(rotation) = (unsafe { read(rotation) }) else {
        return STATUS_NULL_ARGUMENT;
    };
    // SAFETY: the caller guarantees `state`.
    unsafe { tweak_rigid(world, handle, state, |body| body.set_rotation(rotation)) }
}

/// Sets the linear velocity of a rigid body and wakes it.
///
/// # Safety
///
/// `velocity` must be valid for reads of one `Vec3`, and `state` null or valid
/// for writes of one `RigidState`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_rigid_set_linear_velocity(
    world: u64,
    handle: HandleC,
    velocity: *const Vec3,
    state: *mut RigidState,
) -> i32 {
    // SAFETY: the caller guarantees `velocity`.
    let Some(velocity) = (unsafe { read(velocity) }) else {
        return STATUS_NULL_ARGUMENT;
    };
    // SAFETY: the caller guarantees `state`.
    unsafe {
        tweak_rigid(world, handle, state, |body| {
            body.set_linear_velocity(velocity);
        })
    }
}

/// Sets the angular velocity of a rigid body and wakes it.
///
/// # Safety
///
/// `velocity` must be valid for reads of one `Vec3`, and `state` null or valid
/// for writes of one `RigidState`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_rigid_set_angular_velocity(
    world: u64,
    handle: HandleC,
    velocity: *const Vec3,
    state: *mut RigidState,
) -> i32 {
    // SAFETY: the caller guarantees `velocity`.
    let Some(velocity) = (unsafe { read(velocity) }) else {
        return STATUS_NULL_ARGUMENT;
    };
    // SAFETY: the caller guarantees `state`.
    unsafe {
        tweak_rigid(world, handle, state, |body| {
            body.set_angular_velocity(velocity);
        })
    }
}

/// Overrides the mass computed from the shapes and wakes the body; a mass that
/// is not positive is refused.
///
/// # Safety
///
/// `state` must be null or valid for writes of one `RigidState`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_rigid_set_mass(
    world: u64,
    handle: HandleC,
    kilograms: f32,
    state: *mut RigidState,
) -> i32 {
    // SAFETY: guaranteed by the caller.
    unsafe { edit_rigid(world, handle, state, |body| body.set_mass(kilograms)) }
}

/// Discards the mass override and wakes the body.
///
/// # Safety
///
/// `state` must be null or valid for writes of one `RigidState`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_rigid_reset_mass_properties(
    world: u64,
    handle: HandleC,
    state: *mut RigidState,
) -> i32 {
    // SAFETY: guaranteed by the caller.
    unsafe { tweak_rigid(world, handle, state, Rigid::reset_mass_properties) }
}

/// Sets the multiplier applied to gravity.
///
/// # Safety
///
/// `state` must be null or valid for writes of one `RigidState`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_rigid_set_gravity_scale(
    world: u64,
    handle: HandleC,
    scale: f32,
    state: *mut RigidState,
) -> i32 {
    // SAFETY: guaranteed by the caller.
    unsafe { tweak_rigid(world, handle, state, |body| body.set_gravity_scale(scale)) }
}

/// Sets the linear damping, clamped to zero or more.
///
/// # Safety
///
/// `state` must be null or valid for writes of one `RigidState`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_rigid_set_linear_damp(
    world: u64,
    handle: HandleC,
    damp: f32,
    state: *mut RigidState,
) -> i32 {
    // SAFETY: guaranteed by the caller.
    unsafe { tweak_rigid(world, handle, state, |body| body.set_linear_damp(damp)) }
}

/// Sets the angular damping, clamped to zero or more.
///
/// # Safety
///
/// `state` must be null or valid for writes of one `RigidState`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_rigid_set_angular_damp(
    world: u64,
    handle: HandleC,
    damp: f32,
    state: *mut RigidState,
) -> i32 {
    // SAFETY: guaranteed by the caller.
    unsafe { tweak_rigid(world, handle, state, |body| body.set_angular_damp(damp)) }
}

/// Changes the linear velocity of a rigid body by an impulse through its
/// centre of mass and wakes it.
///
/// # Safety
///
/// `impulse` must be valid for reads of one `Vec3`, and `state` null or valid
/// for writes of one `RigidState`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_rigid_apply_central_impulse(
    world: u64,
    handle: HandleC,
    impulse: *const Vec3,
    state: *mut RigidState,
) -> i32 {
    // SAFETY: the caller guarantees `impulse`.
    let Some(impulse) = (unsafe { read(impulse) }) else {
        return STATUS_NULL_ARGUMENT;
    };
    // SAFETY: the caller guarantees `state`.
    unsafe {
        tweak_rigid(world, handle, state, |body| {
            body.apply_central_impulse(impulse);
        })
    }
}

/// Applies an impulse to a rigid body at a world position and wakes it.
///
/// # Safety
///
/// `impulse` and `position` must be valid for reads of one `Vec3`, and `state`
/// null or valid for writes of one `RigidState`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_rigid_apply_impulse(
    world: u64,
    handle: HandleC,
    impulse: *const Vec3,
    position: *const Vec3,
    state: *mut RigidState,
) -> i32 {
    // SAFETY: the caller guarantees both pointers.
    let (Some(impulse), Some(position)) = (unsafe { (read(impulse), read(position)) }) else {
        return STATUS_NULL_ARGUMENT;
    };
    // SAFETY: the caller guarantees `state`.
    unsafe {
        tweak_rigid(world, handle, state, |body| {
            body.apply_impulse(impulse, position);
        })
    }
}

/// Changes the angular velocity of a rigid body by a torque impulse and wakes
/// it.
///
/// # Safety
///
/// `impulse` must be valid for reads of one `Vec3`, and `state` null or valid
/// for writes of one `RigidState`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_rigid_apply_torque_impulse(
    world: u64,
    handle: HandleC,
    impulse: *const Vec3,
    state: *mut RigidState,
) -> i32 {
    // SAFETY: the caller guarantees `impulse`.
    let Some(impulse) = (unsafe { read(impulse) }) else {
        return STATUS_NULL_ARGUMENT;
    };
    // SAFETY: the caller guarantees `state`.
    unsafe {
        tweak_rigid(world, handle, state, |body| {
            body.apply_torque_impulse(impulse);
        })
    }
}

/// Accumulates a force through the centre of mass for the next step and wakes
/// the body.
///
/// # Safety
///
/// `force` must be valid for reads of one `Vec3`, and `state` null or valid for
/// writes of one `RigidState`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_rigid_apply_central_force(
    world: u64,
    handle: HandleC,
    force: *const Vec3,
    state: *mut RigidState,
) -> i32 {
    // SAFETY: the caller guarantees `force`.
    let Some(force) = (unsafe { read(force) }) else {
        return STATUS_NULL_ARGUMENT;
    };
    // SAFETY: the caller guarantees `state`.
    unsafe {
        tweak_rigid(world, handle, state, |body| {
            body.apply_central_force(force);
        })
    }
}

/// Accumulates a force at a world position for the next step and wakes the
/// body.
///
/// # Safety
///
/// `force` and `position` must be valid for reads of one `Vec3`, and `state`
/// null or valid for writes of one `RigidState`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_rigid_apply_force(
    world: u64,
    handle: HandleC,
    force: *const Vec3,
    position: *const Vec3,
    state: *mut RigidState,
) -> i32 {
    // SAFETY: the caller guarantees both pointers.
    let (Some(force), Some(position)) = (unsafe { (read(force), read(position)) }) else {
        return STATUS_NULL_ARGUMENT;
    };
    // SAFETY: the caller guarantees `state`.
    unsafe {
        tweak_rigid(world, handle, state, |body| {
            body.apply_force(force, position);
        })
    }
}

/// Accumulates a torque for the next step and wakes the body.
///
/// # Safety
///
/// `torque` must be valid for reads of one `Vec3`, and `state` null or valid
/// for writes of one `RigidState`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_rigid_apply_torque(
    world: u64,
    handle: HandleC,
    torque: *const Vec3,
    state: *mut RigidState,
) -> i32 {
    // SAFETY: the caller guarantees `torque`.
    let Some(torque) = (unsafe { read(torque) }) else {
        return STATUS_NULL_ARGUMENT;
    };
    // SAFETY: the caller guarantees `state`.
    unsafe { tweak_rigid(world, handle, state, |body| body.apply_torque(torque)) }
}

/// Sets a force applied every step and wakes the body.
///
/// # Safety
///
/// `force` must be valid for reads of one `Vec3`, and `state` null or valid for
/// writes of one `RigidState`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_rigid_set_constant_force(
    world: u64,
    handle: HandleC,
    force: *const Vec3,
    state: *mut RigidState,
) -> i32 {
    // SAFETY: the caller guarantees `force`.
    let Some(force) = (unsafe { read(force) }) else {
        return STATUS_NULL_ARGUMENT;
    };
    // SAFETY: the caller guarantees `state`.
    unsafe {
        tweak_rigid(world, handle, state, |body| {
            body.set_constant_force(force);
        })
    }
}

/// Sets a torque applied every step and wakes the body.
///
/// # Safety
///
/// `torque` must be valid for reads of one `Vec3`, and `state` null or valid
/// for writes of one `RigidState`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_rigid_set_constant_torque(
    world: u64,
    handle: HandleC,
    torque: *const Vec3,
    state: *mut RigidState,
) -> i32 {
    // SAFETY: the caller guarantees `torque`.
    let Some(torque) = (unsafe { read(torque) }) else {
        return STATUS_NULL_ARGUMENT;
    };
    // SAFETY: the caller guarantees `state`.
    unsafe {
        tweak_rigid(world, handle, state, |body| {
            body.set_constant_torque(torque);
        })
    }
}

/// Includes or excludes a rigid body from simulation.
///
/// # Safety
///
/// `state` must be null or valid for writes of one `RigidState`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_rigid_set_simulated(
    world: u64,
    handle: HandleC,
    simulated: u32,
    state: *mut RigidState,
) -> i32 {
    // SAFETY: guaranteed by the caller.
    unsafe {
        tweak_rigid(world, handle, state, |body| {
            body.set_simulated(simulated != 0);
        })
    }
}

/// Enables or disables continuous collision detection for a rigid body.
///
/// # Safety
///
/// `state` must be null or valid for writes of one `RigidState`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_rigid_set_bullet(
    world: u64,
    handle: HandleC,
    bullet: u32,
    state: *mut RigidState,
) -> i32 {
    // SAFETY: guaranteed by the caller.
    unsafe { tweak_rigid(world, handle, state, |body| body.set_bullet(bullet != 0)) }
}

/// Allows or forbids a rigid body to sleep; forbidding wakes it.
///
/// # Safety
///
/// `state` must be null or valid for writes of one `RigidState`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_rigid_set_can_sleep(
    world: u64,
    handle: HandleC,
    can_sleep: u32,
    state: *mut RigidState,
) -> i32 {
    // SAFETY: guaranteed by the caller.
    unsafe {
        tweak_rigid(world, handle, state, |body| {
            body.set_can_sleep(can_sleep != 0);
        })
    }
}

/// Puts a rigid body to sleep, zeroing its velocities, or wakes it.
///
/// # Safety
///
/// `state` must be null or valid for writes of one `RigidState`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_rigid_set_sleeping(
    world: u64,
    handle: HandleC,
    sleeping: u32,
    state: *mut RigidState,
) -> i32 {
    // SAFETY: guaranteed by the caller.
    unsafe {
        tweak_rigid(world, handle, state, |body| {
            body.set_sleeping(sleeping != 0);
        })
    }
}

/// Creates a static body and writes its handle and initial state.
///
/// # Safety
///
/// `handle` must be valid for writes of one `HandleC`, and `state` null or
/// valid for writes of one `StaticStateC`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_create_static(
    world: u64,
    handle: *mut HandleC,
    state: *mut StaticStateC,
) -> i32 {
    with_status(world, |entry| {
        let created = entry.world.create_static_body();
        // SAFETY: the caller guarantees both pointers.
        unsafe {
            write(handle, static_handle_c(created));
            if let Some(body) = entry.world.find_static_body(created) {
                write(state, static_state_of(body));
            }
        }
        STATUS_OK
    })
}

/// Destroys a static body together with its contacts.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_physics_destroy_static(world: u64, handle: HandleC) -> i32 {
    with_status(world, |entry| {
        match entry.world.destroy_static_body(static_handle(handle)) {
            Ok(()) => STATUS_OK,
            Err(_) => STATUS_STALE_HANDLE,
        }
    })
}

/// Tells whether a handle refers to a live static body; zero or one.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_physics_has_static(world: u64, handle: HandleC) -> u32 {
    with_entry(world, 0, |entry| {
        u32::from(entry.world.has_static_body(static_handle(handle)))
    })
}

/// Lists the live static bodies in the order the world keeps them and returns
/// the full count.
///
/// # Safety
///
/// `handles` must be valid for writes of `capacity` values when `capacity` is
/// not zero.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_static_handles(
    world: u64,
    handles: *mut HandleC,
    capacity: usize,
) -> usize {
    with_entry(world, 0, |entry| {
        let listed: Vec<HandleC> = entry
            .world
            .static_bodies()
            .iter()
            .map(|handle| static_handle_c(*handle))
            .collect();
        // SAFETY: the caller guarantees `handles`.
        unsafe { write_items(&listed, handles, capacity) }
    })
}

/// Reads the state of a static body.
///
/// # Safety
///
/// `state` must be valid for writes of one `StaticStateC`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_static_state(
    world: u64,
    handle: HandleC,
    state: *mut StaticStateC,
) -> i32 {
    with_status(world, |entry| {
        match entry.world.find_static_body(static_handle(handle)) {
            Some(body) => {
                // SAFETY: the caller guarantees `state`.
                unsafe { write(state, static_state_of(body)) };
                STATUS_OK
            }
            None => STATUS_STALE_HANDLE,
        }
    })
}

/// Appends a box to a static body, raising its half extents to the minimum.
/// Writes the index of the new shape and the box as stored.
///
/// # Safety
///
/// `shape` must be valid for reads of one `BoxC`; `state`, `index` and `stored`
/// must each be null or valid for writes of one value.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_static_add_box(
    world: u64,
    handle: HandleC,
    shape: *const BoxC,
    state: *mut StaticStateC,
    index: *mut u32,
    stored: *mut BoxC,
) -> i32 {
    // SAFETY: the caller guarantees `shape`.
    let Some(shape) = (unsafe { read(shape) }) else {
        return STATUS_NULL_ARGUMENT;
    };
    let mut added = None;
    // SAFETY: the caller guarantees `state`.
    let status = unsafe {
        tweak_static(world, handle, state, |body| {
            let position = body.add_box(&shape.into());
            added = body
                .boxes()
                .get(position as usize)
                .map(|kept| (position, *kept));
        })
    };
    if let Some((position, kept)) = added {
        // SAFETY: the caller guarantees `index` and `stored`.
        unsafe {
            write(index, position);
            write(stored, BoxC::from(kept));
        }
    }
    status
}

/// Removes a shape of a static body, shifting later shapes down.
///
/// # Safety
///
/// `state` must be null or valid for writes of one `StaticStateC`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_static_remove_shape(
    world: u64,
    handle: HandleC,
    index: u32,
    state: *mut StaticStateC,
) -> i32 {
    // SAFETY: guaranteed by the caller.
    unsafe { edit_static(world, handle, state, |body| body.remove_shape(index)) }
}

/// Removes every shape of a static body.
///
/// # Safety
///
/// `state` must be null or valid for writes of one `StaticStateC`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_static_clear_shapes(
    world: u64,
    handle: HandleC,
    state: *mut StaticStateC,
) -> i32 {
    // SAFETY: guaranteed by the caller.
    unsafe { tweak_static(world, handle, state, Static::clear_shapes) }
}

/// Sets the pose of a static body, normalising the rotation.
///
/// # Safety
///
/// `transform` must be valid for reads of one `Transform`, and `state` null or
/// valid for writes of one `StaticStateC`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_static_set_transform(
    world: u64,
    handle: HandleC,
    transform: *const Transform,
    state: *mut StaticStateC,
) -> i32 {
    // SAFETY: the caller guarantees `transform`.
    let Some(transform) = (unsafe { read(transform) }) else {
        return STATUS_NULL_ARGUMENT;
    };
    // SAFETY: the caller guarantees `state`.
    unsafe { tweak_static(world, handle, state, |body| body.set_transform(&transform)) }
}

/// Sets the world position of a static body, keeping its rotation.
///
/// # Safety
///
/// `position` must be valid for reads of one `Vec3`, and `state` null or valid
/// for writes of one `StaticStateC`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_static_set_position(
    world: u64,
    handle: HandleC,
    position: *const Vec3,
    state: *mut StaticStateC,
) -> i32 {
    // SAFETY: the caller guarantees `position`.
    let Some(position) = (unsafe { read(position) }) else {
        return STATUS_NULL_ARGUMENT;
    };
    // SAFETY: the caller guarantees `state`.
    unsafe { tweak_static(world, handle, state, |body| body.set_position(position)) }
}

/// Sets the rotation of a static body, normalised, keeping its position.
///
/// # Safety
///
/// `rotation` must be valid for reads of one `Quat`, and `state` null or valid
/// for writes of one `StaticStateC`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_static_set_rotation(
    world: u64,
    handle: HandleC,
    rotation: *const Quat,
    state: *mut StaticStateC,
) -> i32 {
    // SAFETY: the caller guarantees `rotation`.
    let Some(rotation) = (unsafe { read(rotation) }) else {
        return STATUS_NULL_ARGUMENT;
    };
    // SAFETY: the caller guarantees `state`.
    unsafe { tweak_static(world, handle, state, |body| body.set_rotation(rotation)) }
}

/// Enables or disables simulation of a static body.
///
/// # Safety
///
/// `state` must be null or valid for writes of one `StaticStateC`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_static_set_simulated(
    world: u64,
    handle: HandleC,
    simulated: u32,
    state: *mut StaticStateC,
) -> i32 {
    // SAFETY: guaranteed by the caller.
    unsafe {
        tweak_static(world, handle, state, |body| {
            body.set_simulated(simulated != 0);
        })
    }
}

/// Marks a static body as kinematic or not.
///
/// # Safety
///
/// `state` must be null or valid for writes of one `StaticStateC`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_static_set_kinematic(
    world: u64,
    handle: HandleC,
    kinematic: u32,
    state: *mut StaticStateC,
) -> i32 {
    // SAFETY: guaranteed by the caller.
    unsafe {
        tweak_static(world, handle, state, |body| {
            body.set_kinematic(kinematic != 0);
        })
    }
}

/// Replaces the settings and writes them back as the world keeps them, with
/// substeps, steps per frame and step length raised to their minimums.
///
/// # Safety
///
/// `settings` must be valid for reads of one `SettingsC`, and `kept` null or
/// valid for writes of one.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_set_settings(
    world: u64,
    settings: *const SettingsC,
    kept: *mut SettingsC,
) -> i32 {
    // SAFETY: the caller guarantees `settings`.
    let Some(settings) = (unsafe { read(settings) }) else {
        return STATUS_NULL_ARGUMENT;
    };
    with_status(world, |entry| {
        entry.world.set_settings(&settings.into());
        // SAFETY: the caller guarantees `kept`.
        unsafe { write(kept, SettingsC::from(*entry.world.settings())) };
        STATUS_OK
    })
}

/// Reads the settings as the world keeps them.
///
/// # Safety
///
/// `settings` must be valid for writes of one `SettingsC`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_settings(world: u64, settings: *mut SettingsC) -> i32 {
    with_status(world, |entry| {
        // SAFETY: the caller guarantees `settings`.
        unsafe { write(settings, SettingsC::from(*entry.world.settings())) };
        STATUS_OK
    })
}

/// Sets the gravity.
///
/// # Safety
///
/// `gravity` must be valid for reads of one `Vec3`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_set_gravity(world: u64, gravity: *const Vec3) -> i32 {
    // SAFETY: the caller guarantees `gravity`.
    let Some(gravity) = (unsafe { read(gravity) }) else {
        return STATUS_NULL_ARGUMENT;
    };
    with_status(world, |entry| {
        entry.world.set_gravity(gravity);
        STATUS_OK
    })
}

/// Casts a ray against all shapes and returns one when it hit, writing the
/// closest hit.
///
/// # Safety
///
/// `query` must be valid for reads of one `RayQueryC`, and `hit` for writes of
/// one `RayHitC`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_ray_cast(
    world: u64,
    query: *const RayQueryC,
    hit: *mut RayHitC,
) -> u32 {
    // SAFETY: the caller guarantees `query`.
    let Some(query) = (unsafe { read(query) }) else {
        return 0;
    };
    with_entry(world, 0, |entry| {
        let query = ray_cast::Query::from(query);
        entry.world.ray_cast(&query).map_or(0, |found| {
            // SAFETY: the caller guarantees `hit`.
            unsafe { write(hit, RayHitC::from(found)) };
            1
        })
    })
}

/// Sweeps a box through the world and returns one when it hit, writing the
/// first hit.
///
/// # Safety
///
/// `query` must be valid for reads of one `ShapeCastQueryC`, and `hit` for
/// writes of one `ShapeCastHitC`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_shape_cast(
    world: u64,
    query: *const ShapeCastQueryC,
    hit: *mut ShapeCastHitC,
) -> u32 {
    // SAFETY: the caller guarantees `query`.
    let Some(query) = (unsafe { read(query) }) else {
        return 0;
    };
    with_entry(world, 0, |entry| {
        let query = shape_cast::Query::from(query);
        entry.world.shape_cast(&query).map_or(0, |found| {
            // SAFETY: the caller guarantees `hit`.
            unsafe { write(hit, ShapeCastHitC::from(found)) };
            1
        })
    })
}

/// Finds the shapes overlapping a box, writing up to `capacity` contacts, and
/// returns how many were written.
///
/// # Safety
///
/// `query` must be valid for reads of one `OverlapQueryC`, and `contacts` for
/// writes of `capacity` values when `capacity` is not zero.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_shape_overlap(
    world: u64,
    query: *const OverlapQueryC,
    contacts: *mut OverlapContactC,
    capacity: usize,
) -> usize {
    // SAFETY: the caller guarantees `query`.
    let Some(query) = (unsafe { read(query) }) else {
        return 0;
    };
    if contacts.is_null() || capacity == 0 {
        return 0;
    }
    with_entry(world, 0, |entry| {
        let query = shape_cast::OverlapQuery::from(query);
        let mut found =
            vec![shape_cast::OverlapContact::default(); capacity.min(MAX_OVERLAP_OUTPUT)];
        let count = entry.world.shape_overlap(&query, &mut found);
        let converted: Vec<OverlapContactC> = found
            .iter()
            .take(count)
            .map(|contact| OverlapContactC::from(*contact))
            .collect();
        // SAFETY: the caller guarantees `contacts` holds `capacity` values.
        unsafe { write_items(&converted, contacts, capacity) };
        count
    })
}

/// Most overlap contacts one call writes, matching the candidate limit of the
/// query times the manifold points a candidate can add.
const MAX_OVERLAP_OUTPUT: usize = 4096;

/// Advances the simulation by one fixed step.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_physics_step(world: u64) -> i32 {
    with_status(world, |entry| {
        entry.world.step();
        STATUS_OK
    })
}

/// Takes the bodies whose state changed since the last call. Writes how many
/// rigid and static bodies are waiting to be read.
///
/// # Safety
///
/// `rigid_count` and `static_count` must be valid for writes of one `usize`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_collect_changed(
    world: u64,
    rigid_count: *mut usize,
    static_count: *mut usize,
) -> i32 {
    with_status(world, |entry| {
        entry.changed_rigid = entry.world.take_changed_bodies();
        entry.changed_static = entry.world.take_changed_statics();
        // SAFETY: the caller guarantees both pointers.
        unsafe {
            write(rigid_count, entry.changed_rigid.len());
            write(static_count, entry.changed_static.len());
        }
        STATUS_OK
    })
}

/// Copies the rigid bodies the latest `collect_changed` took, with their
/// states, and returns the full count.
///
/// # Safety
///
/// `handles` and `states` must be valid for writes of `capacity` values when
/// `capacity` is not zero.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_read_changed_rigid(
    world: u64,
    handles: *mut HandleC,
    states: *mut RigidState,
    capacity: usize,
) -> usize {
    with_entry(world, 0, |entry| {
        let listed: Vec<HandleC> = entry
            .changed_rigid
            .iter()
            .map(|handle| rigid_handle_c(*handle))
            .collect();
        let current: Vec<RigidState> = entry
            .changed_rigid
            .iter()
            .filter_map(|handle| entry.world.rigid_state(*handle))
            .collect();
        if current.len() != listed.len() {
            return 0;
        }
        // SAFETY: the caller guarantees both buffers.
        unsafe {
            write_items(&current, states, capacity);
            write_items(&listed, handles, capacity)
        }
    })
}

/// Copies the static bodies the latest `collect_changed` took, with their
/// states, and returns the full count.
///
/// # Safety
///
/// `handles` and `states` must be valid for writes of `capacity` values when
/// `capacity` is not zero.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_read_changed_static(
    world: u64,
    handles: *mut HandleC,
    states: *mut StaticStateC,
    capacity: usize,
) -> usize {
    with_entry(world, 0, |entry| {
        let listed: Vec<HandleC> = entry
            .changed_static
            .iter()
            .map(|handle| static_handle_c(*handle))
            .collect();
        let current: Vec<StaticStateC> = entry
            .changed_static
            .iter()
            .filter_map(|handle| entry.world.find_static_body(*handle))
            .map(static_state_of)
            .collect();
        if current.len() != listed.len() {
            return 0;
        }
        // SAFETY: the caller guarantees both buffers.
        unsafe {
            write_items(&current, states, capacity);
            write_items(&listed, handles, capacity)
        }
    })
}

/// Copies the contact events of the last step and returns the full count.
///
/// # Safety
///
/// `events` must be valid for writes of `capacity` values when `capacity` is
/// not zero.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_read_contact_events(
    world: u64,
    events: *mut EventC,
    capacity: usize,
) -> usize {
    with_entry(world, 0, |entry| {
        let listed: Vec<EventC> = entry
            .world
            .contact_events()
            .iter()
            .map(|event| EventC::from(*event))
            .collect();
        // SAFETY: the caller guarantees `events`.
        unsafe { write_items(&listed, events, capacity) }
    })
}

/// Copies the impact samples of the last step and returns the full count.
///
/// # Safety
///
/// `impacts` must be valid for writes of `capacity` values when `capacity` is
/// not zero.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_read_impacts(
    world: u64,
    impacts: *mut ImpactC,
    capacity: usize,
) -> usize {
    with_entry(world, 0, |entry| {
        let listed: Vec<ImpactC> = entry
            .world
            .impacts()
            .iter()
            .map(|impact| ImpactC::from(*impact))
            .collect();
        // SAFETY: the caller guarantees `impacts`.
        unsafe { write_items(&listed, impacts, capacity) }
    })
}

/// Reads the counters of the last step.
///
/// # Safety
///
/// `stats` must be valid for writes of one `StatsC`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_physics_stats(world: u64, stats: *mut StatsC) -> i32 {
    with_status(world, |entry| {
        // SAFETY: the caller guarantees `stats`.
        unsafe { write(stats, StatsC::from(*entry.world.stats())) };
        STATUS_OK
    })
}

/// Returns the number of steps run.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_physics_step_index(world: u64) -> u64 {
    with_entry(world, 0, |entry| entry.world.step_index())
}
