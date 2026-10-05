//! The behaviour callback calls: Rust decides the order in which the host's
//! behaviours are created, enabled, updated, told of events and torn down, and
//! asks the host to perform each step that touches an object it owns.
//!
//! A call names the runtime and the entity world by token and carries a host:
//! a pointer handed back to every callback and the callback itself. The
//! bookkeeping is locked only while one step reads it, never across a callback,
//! because a behaviour may call back into the runtime from inside a step.

#![allow(
    unsafe_code,
    reason = "this module is where the caller's raw pointers become slices and references"
)]

use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::slice;
use std::sync::PoisonError;

use voxel_scene::{
    Access, Call, Counts, Driver, Failure, Host, Runtime, SlotId, Spawn, SpawnToken, Spawned,
    World, Zone,
};

use super::audio_types::HandleC;
use super::entities::with_world;
use super::runtime::RUNTIMES;

/// The steps the driver asks the host to perform.
#[repr(u32)]
#[derive(Clone, Copy)]
enum Op {
    /// Initialize a behaviour.
    Initialize = 0,
    /// Enable a behaviour.
    Enable = 1,
    /// Disable a behaviour.
    Disable = 2,
    /// Disable and destroy a behaviour.
    Teardown = 3,
    /// Free a behaviour's object.
    Drop = 4,
    /// Run a behaviour's fixed update.
    FixedUpdate = 5,
    /// Run a behaviour's update.
    Update = 6,
    /// Deliver a contact event.
    Contact = 7,
    /// Deliver a voxel destruction event.
    Destruction = 8,
    /// Deliver an animation event.
    AnimationEvent = 9,
    /// Deliver an animation status event.
    AnimationStatus = 10,
    /// Open a host profiler zone.
    ZoneBegin = 11,
    /// Close the host profiler zone.
    ZoneEnd = 12,
    /// Erase dropped slots.
    Sweep = 13,
    /// Free every behaviour object.
    ClearObjects = 14,
    /// Advance the animations.
    AdvanceAnimations = 15,
    /// Advance the particles.
    AdvanceParticles = 16,
    /// Gather the step's events.
    CollectEvents = 17,
    /// Forget the animation events.
    ClearAnimationEvents = 18,
    /// Destroy the queued entities.
    FlushDestroyQueue = 19,
    /// Stage the queued replacement scene.
    TakeReplacement = 20,
    /// Forget a spawn payload.
    ForgetSpawn = 21,
    /// Take a spawn payload.
    BeginSpawn = 22,
    /// Realize the spawn taken last.
    RealizeSpawn = 23,
    /// Keep the spawn realized last.
    CommitSpawn = 24,
    /// Validate the staged scene.
    ValidateStaged = 25,
    /// Keep the staged scene as the replacement.
    StoreQueued = 26,
    /// Realize the staged scene.
    RealizeStaged = 27,
    /// Construct the behaviours of the realization.
    Construct = 28,
    /// Destroy the realization of the loaded scene.
    DestroyRealization = 29,
    /// Destroy the scene's realizations and its spawns'.
    UnloadScene = 30,
    /// Forget diagnostics, error, events and spawn payloads.
    ClearState = 31,
    /// Set the error text.
    SetError = 32,
    /// The last failure was absorbed.
    Handled = 33,
}

/// What the driver and the host pass each other for one op; mirrors
/// `VoxelSceneIo`.
#[repr(C)]
pub struct IoC {
    /// A behaviour id or spawn token in; the first behaviour's id out.
    id: u64,
    /// An event index or zone number in.
    index: u32,
    /// A flag in or out, as each op says.
    flag: u32,
    /// The first count out.
    first: u32,
    /// The second count out.
    second: u32,
    /// The spawned root out.
    root: HandleC,
    /// Text in, or the message of a failure out.
    text: *const u8,
    /// The length of the text.
    text_length: usize,
    /// Out of a failed op: 1 a standard exception with its message in the text,
    /// 2 anything else.
    failure: u32,
    /// Alignment of the struct.
    padding: u32,
}

const _: () = assert!(size_of::<IoC>() == 56);

/// The call that performs one op; returns nonzero when it failed.
type PerformC = unsafe extern "C" fn(user: *mut c_void, op: u32, io: *mut IoC) -> i32;

/// The host as C++ lays it out; mirrors `VoxelSceneHost`.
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

/// The bookkeeping a call names, locked one step at a time.
struct Registered {
    /// Token of the runtime.
    runtime: u64,
    /// Token of the entity world.
    world: u64,
}

impl Access for Registered {
    /// Locks the runtime and reads the world for one step.
    fn with<R>(&self, action: impl FnOnce(&mut Runtime, &World) -> R) -> Option<R> {
        let entry = RUNTIMES.get(self.runtime)?;
        let mut runtime = entry.lock().unwrap_or_else(PoisonError::into_inner);
        with_world(self.world, None, |world| Some(action(&mut runtime, world)))
    }
}

/// The host behind its callback.
struct Callback<'a> {
    /// The callback table.
    host: &'a HostC,
}

impl Callback<'_> {
    /// An empty io.
    const fn io() -> IoC {
        IoC {
            id: 0,
            index: 0,
            flag: 0,
            first: 0,
            second: 0,
            root: HandleC {
                index: 0,
                generation: 0,
            },
            text: std::ptr::null(),
            text_length: 0,
            failure: 0,
            padding: 0,
        }
    }

    /// Performs an op; the failure of one that failed.
    fn perform(&mut self, op: Op, io: &mut IoC) -> Result<(), Failure> {
        // SAFETY: the caller of the entry point guarantees the callback may be
        // called with its `user` pointer and a valid io for the call.
        let failed = unsafe { (self.host.perform)(self.host.user, op as u32, io) };
        if failed == 0 {
            return Ok(());
        }
        let message = (io.failure == 1).then(|| {
            if io.text.is_null() {
                String::new()
            } else {
                // SAFETY: the host leaves a message of `text_length` bytes at
                // `text` that stays valid until its next callback.
                let bytes = unsafe { slice::from_raw_parts(io.text, io.text_length) };
                String::from_utf8_lossy(bytes).into_owned()
            }
        });
        Err(Failure { message })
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
}

impl Host for Callback<'_> {
    /// Performs a call on a behaviour.
    fn call(&mut self, id: SlotId, call: Call) -> Result<(), Failure> {
        let (op, index) = match call {
            Call::Initialize => (Op::Initialize, 0),
            Call::Enable => (Op::Enable, 0),
            Call::Disable => (Op::Disable, 0),
            Call::Teardown => (Op::Teardown, 0),
            Call::Drop => (Op::Drop, 0),
            Call::FixedUpdate => (Op::FixedUpdate, 0),
            Call::Update => (Op::Update, 0),
            Call::Contact(index) => (Op::Contact, index),
            Call::Destruction(index) => (Op::Destruction, index),
            Call::AnimationEvent(index) => (Op::AnimationEvent, index),
            Call::AnimationStatus(index) => (Op::AnimationStatus, index),
        };
        let mut io = Self::io();
        io.id = id;
        io.index = index;
        self.perform(op, &mut io)
    }

    /// Opens a zone in the host's profiler.
    fn zone_begin(&mut self, zone: Zone) {
        self.run(Op::ZoneBegin, |io| {
            io.index = match zone {
                Zone::FixedUpdate => 0,
                Zone::Update => 1,
            };
        });
    }

    /// Closes the host's zone.
    fn zone_end(&mut self) {
        self.run(Op::ZoneEnd, |_| ());
    }

    /// Erases the dropped slots.
    fn sweep(&mut self) {
        self.run(Op::Sweep, |_| ());
    }

    /// Frees every behaviour object.
    fn clear_objects(&mut self) {
        self.run(Op::ClearObjects, |_| ());
    }

    /// Advances the animations.
    fn advance_animations(&mut self) -> Counts {
        let io = self.run(Op::AdvanceAnimations, |_| ());
        Counts {
            first: io.first,
            second: io.second,
        }
    }

    /// Advances the particles.
    fn advance_particles(&mut self) {
        self.run(Op::AdvanceParticles, |_| ());
    }

    /// Gathers the step's events.
    fn collect_events(&mut self) -> Counts {
        let io = self.run(Op::CollectEvents, |_| ());
        Counts {
            first: io.first,
            second: io.second,
        }
    }

    /// Forgets the animation events.
    fn clear_animation_events(&mut self) {
        self.run(Op::ClearAnimationEvents, |_| ());
    }

    /// Destroys the queued entities.
    fn flush_destroy_queue(&mut self) -> Result<(), Failure> {
        let mut io = Self::io();
        self.perform(Op::FlushDestroyQueue, &mut io)
    }

    /// Stages the queued replacement.
    fn take_replacement(&mut self) -> bool {
        self.run(Op::TakeReplacement, |_| ()).flag != 0
    }

    /// Forgets a spawn payload.
    fn forget_spawn(&mut self, token: SpawnToken) {
        self.run(Op::ForgetSpawn, |io| io.id = token);
    }

    /// Takes a spawn payload and checks its parent.
    fn begin_spawn(&mut self, token: SpawnToken) -> Spawn {
        match self.run(Op::BeginSpawn, |io| io.id = token).flag {
            1 => Spawn::ParentMissing,
            2 => Spawn::Ready,
            _ => Spawn::Unknown,
        }
    }

    /// Realizes the spawn taken last.
    fn realize_spawn(&mut self) -> Result<Spawned, Failure> {
        let mut io = Self::io();
        self.perform(Op::RealizeSpawn, &mut io)?;
        Ok(Spawned {
            first: io.id,
            root: io.root.into(),
        })
    }

    /// Keeps the spawn realized last.
    fn commit_spawn(&mut self) {
        self.run(Op::CommitSpawn, |_| ());
    }

    /// Validates the staged scene.
    fn validate_staged(&mut self, queued: bool) -> bool {
        self.run(Op::ValidateStaged, |io| io.flag = u32::from(queued))
            .flag
            != 0
    }

    /// Keeps the staged scene as the replacement.
    fn store_queued(&mut self) {
        self.run(Op::StoreQueued, |_| ());
    }

    /// Realizes the staged scene.
    fn realize_staged(&mut self) -> Result<(), Failure> {
        let mut io = Self::io();
        self.perform(Op::RealizeStaged, &mut io)
    }

    /// Constructs the realization's behaviours.
    fn construct(&mut self) -> Result<SlotId, Failure> {
        let mut io = Self::io();
        self.perform(Op::Construct, &mut io)?;
        Ok(io.id)
    }

    /// Destroys the loaded scene's realization.
    fn destroy_realization(&mut self) {
        self.run(Op::DestroyRealization, |_| ());
    }

    /// Destroys the scene's realizations and its spawns'.
    fn unload_scene(&mut self) {
        self.run(Op::UnloadScene, |_| ());
    }

    /// Forgets diagnostics, error, events and spawn payloads.
    fn clear_state(&mut self) {
        self.run(Op::ClearState, |_| ());
    }

    /// Sets the error text.
    fn set_error(&mut self, text: &str) {
        self.run(Op::SetError, |io| {
            io.text = text.as_ptr();
            io.text_length = text.len();
        });
    }

    /// Tells the host the failure was absorbed.
    fn handled(&mut self) {
        self.run(Op::Handled, |_| ());
    }
}

/// Runs a driver step against a host and maps its outcome to a status.
///
/// # Safety
///
/// `host` must be null or point to a [`HostC`] whose callback may be called with
/// its `user` pointer for the duration of the call.
unsafe fn drive(
    runtime: u64,
    world: u64,
    host: *const HostC,
    step: impl FnOnce(&Driver<'_, Registered>, &mut Callback<'_>) -> Result<(), Failure>,
) -> i32 {
    // SAFETY: guaranteed by the caller.
    let Some(host) = (unsafe { host.as_ref() }) else {
        return STATUS_PANIC;
    };
    catch_unwind(AssertUnwindSafe(|| {
        let access = Registered { runtime, world };
        let driver = Driver::new(&access);
        let mut callback = Callback { host };
        match step(&driver, &mut callback) {
            Ok(()) => STATUS_OK,
            Err(_) => STATUS_FAILED,
        }
    }))
    .unwrap_or(STATUS_PANIC)
}

/// Runs the fixed update of the runnable behaviours.
///
/// # Safety
///
/// See [`drive`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_scene_fixed_update(
    runtime: u64,
    world: u64,
    host: *const HostC,
) -> i32 {
    // SAFETY: guaranteed by the caller.
    unsafe {
        drive(runtime, world, host, |driver, host| {
            driver.fixed_update(host)
        })
    }
}

/// Delivers the contacts and voxel destruction events of a physics step.
///
/// # Safety
///
/// See [`drive`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_scene_after_physics_step(
    runtime: u64,
    world: u64,
    host: *const HostC,
) -> i32 {
    // SAFETY: guaranteed by the caller.
    unsafe {
        drive(runtime, world, host, |driver, host| {
            driver.after_physics_step(host)
        })
    }
}

/// Runs a frame of the behaviours, animations and particles.
///
/// # Safety
///
/// See [`drive`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_scene_update(runtime: u64, world: u64, host: *const HostC) -> i32 {
    // SAFETY: guaranteed by the caller.
    unsafe { drive(runtime, world, host, |driver, host| driver.update(host)) }
}

/// Runs the structural boundary.
///
/// # Safety
///
/// See [`drive`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_scene_structural_boundary(
    runtime: u64,
    world: u64,
    host: *const HostC,
) -> i32 {
    // SAFETY: guaranteed by the caller.
    unsafe {
        drive(runtime, world, host, |driver, host| {
            driver.structural_boundary(host)
        })
    }
}

/// Loads the scene the host staged.
///
/// # Safety
///
/// See [`drive`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_scene_load(runtime: u64, world: u64, host: *const HostC) -> i32 {
    // SAFETY: guaranteed by the caller.
    unsafe { drive(runtime, world, host, |driver, host| driver.load(host)) }
}

/// Validates the scene the host staged and keeps it for the next boundary.
///
/// # Safety
///
/// See [`drive`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_scene_queue(runtime: u64, world: u64, host: *const HostC) -> i32 {
    // SAFETY: guaranteed by the caller.
    unsafe {
        drive(runtime, world, host, |driver, host| {
            driver.queue_scene(host);
            Ok(())
        })
    }
}

/// Unloads the scene.
///
/// # Safety
///
/// See [`drive`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_scene_unload(runtime: u64, world: u64, host: *const HostC) -> i32 {
    // SAFETY: guaranteed by the caller.
    unsafe { drive(runtime, world, host, |driver, host| driver.unload(host)) }
}

/// Tears every behaviour down.
///
/// # Safety
///
/// See [`drive`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_scene_teardown(runtime: u64, world: u64, host: *const HostC) -> i32 {
    // SAFETY: guaranteed by the caller.
    unsafe {
        drive(runtime, world, host, |driver, host| {
            driver.teardown_all(host)
        })
    }
}
