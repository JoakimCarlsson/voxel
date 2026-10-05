//! The behaviour runtime calls: a runtime is named by a nonzero integer, never
//! a pointer. The caller owns the behaviours and names each by the id this side
//! issued; this side keeps their order, activity, subscriptions and the spawn
//! requests, and reads the entity world a token names when it needs to know
//! which entities are active or dying.
//!
//! Every pointer argument is to memory the caller owns, read or written during
//! the call and never kept.

#![allow(
    unsafe_code,
    reason = "this module is where the caller's raw pointers become slices and references"
)]

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::slice;
use std::sync::{Mutex, PoisonError};

use voxel_scene::{Channel, Entry, Handle, Outcome, Runtime, SpawnState};

use super::audio_types::HandleC;
use super::buffer::Buffer;
use super::entities::with_world;
use super::registry::Registry;

/// Every runtime.
pub(super) static RUNTIMES: Registry<Mutex<Runtime>> = Registry::new();

/// Runs `action` on the runtime a token names; `fallback` when there is none or
/// the action panics.
fn with_runtime<R>(token: u64, fallback: R, action: impl FnOnce(&mut Runtime) -> R) -> R {
    let Some(entry) = RUNTIMES.get(token) else {
        return fallback;
    };
    let mut runtime = entry.lock().unwrap_or_else(PoisonError::into_inner);
    catch_unwind(AssertUnwindSafe(|| action(&mut runtime))).unwrap_or(fallback)
}

/// Mirrors `VoxelRuntimeEntry`: a behaviour to add.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct EntryC {
    /// The entity.
    pub entity: HandleC,
    /// The high word of the component's Guid.
    pub component_high: u64,
    /// The low word of the component's Guid.
    pub component_low: u64,
    /// The component type name.
    pub kind: *const u8,
    /// The length of the type name.
    pub kind_length: usize,
    /// Nonzero when the component is authored enabled.
    pub enabled: u32,
    /// Padding.
    pub reserved: u32,
}

/// The size the C++ side asserts.
const _: () = assert!(size_of::<EntryC>() == 48);

/// The values a pointer and length describe; empty for a null or zero-length input.
///
/// # Safety
///
/// When `length` is not zero, `pointer` must be valid for reads of `length`
/// values for the lifetime `'a`.
unsafe fn items<'a, T>(pointer: *const T, length: usize) -> &'a [T] {
    if pointer.is_null() || length == 0 {
        &[]
    } else {
        // SAFETY: guaranteed by the caller.
        unsafe { slice::from_raw_parts(pointer, length) }
    }
}

/// Copies as much of `source` as fits into a caller buffer and returns the full length.
///
/// # Safety
///
/// When `capacity` is not zero, `target` must be valid for writes of `capacity` values.
unsafe fn write_items<T: Copy>(source: &[T], target: *mut T, capacity: usize) -> usize {
    let copied = source.len().min(capacity);
    if copied > 0 && !target.is_null() {
        // SAFETY: guaranteed by the caller.
        let out = unsafe { slice::from_raw_parts_mut(target, copied) };
        out.copy_from_slice(source.get(..copied).unwrap_or_default());
    }
    source.len()
}

/// The channel a number names.
fn channel_of(kind: u32) -> Option<Channel> {
    match kind {
        0 => Some(Channel::Contacts),
        1 => Some(Channel::Destruction),
        2 => Some(Channel::Animation),
        _ => None,
    }
}

/// Creates a runtime and returns its token; zero on failure.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_runtime_create() -> u64 {
    catch_unwind(|| RUNTIMES.insert(Mutex::new(Runtime::new()))).unwrap_or(0)
}

/// Destroys a runtime.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_runtime_destroy(runtime: u64) {
    RUNTIMES.remove(runtime);
}

/// Adds a batch of behaviours and writes their ids, in the order of the entries.
///
/// # Safety
///
/// `entries` must be valid for reads of `count` entries, each pointing to a type
/// name valid for its length, and `ids` for writes of `count` ids.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_runtime_add(
    runtime: u64,
    entries: *const EntryC,
    count: usize,
    ids: *mut u64,
) {
    // SAFETY: the caller guarantees the entries are valid.
    let raw = unsafe { items(entries, count) };
    let converted: Vec<Entry> = raw
        .iter()
        .map(|entry| Entry {
            entity: Handle::from(entry.entity),
            component: (entry.component_high, entry.component_low),
            // SAFETY: the caller guarantees the type name is valid.
            kind: String::from_utf8_lossy(unsafe { items(entry.kind, entry.kind_length) })
                .into_owned(),
            enabled: entry.enabled != 0,
        })
        .collect();
    let issued = with_runtime(runtime, Vec::new(), |state| state.add(&converted));
    // SAFETY: the caller guarantees `ids` is writable for `count` ids.
    unsafe { write_items(&issued, ids, count) };
}

/// The number of behaviours.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_runtime_count(runtime: u64) -> usize {
    with_runtime(runtime, 0, |state| state.len())
}

/// Marks every behaviour from an id onward initialized.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_runtime_initialize_from(runtime: u64, first: u64) {
    with_runtime(runtime, (), |state| state.initialize_from(first));
}

/// Sets whether a behaviour asks to be enabled.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_runtime_set_enabled(runtime: u64, id: u64, enabled: u32) {
    with_runtime(runtime, (), |state| state.set_enabled(id, enabled != 0));
}

/// Finds the next behaviour whose activity must change, from the position the
/// cursor holds, and records the change. Returns nonzero and writes the id and
/// the new activity when one was found.
///
/// # Safety
///
/// `cursor`, `id` and `active` must be valid for reads and writes of one value.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_runtime_next_activation(
    runtime: u64,
    world: u64,
    cursor: *mut usize,
    id: *mut u64,
    active: *mut u32,
) -> u32 {
    // SAFETY: the caller guarantees the pointers are valid.
    let (Some(cursor), Some(id), Some(active)) =
        (unsafe { cursor.as_mut() }, unsafe { id.as_mut() }, unsafe {
            active.as_mut()
        })
    else {
        return 0;
    };
    let found = with_runtime(runtime, None, |state| {
        with_world(world, None, |entities| {
            state.next_activation(entities, cursor)
        })
    });
    match found {
        Some((slot, now_active)) => {
            *id = slot;
            *active = u32::from(now_active);
            1
        }
        None => 0,
    }
}

/// Writes the ids of the initialized, active behaviours in execution order and
/// returns the full count.
///
/// # Safety
///
/// `output` must be valid for writes of `capacity` ids.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_runtime_runnable(
    runtime: u64,
    output: *mut u64,
    capacity: usize,
) -> usize {
    let ids = with_runtime(runtime, Vec::new(), |state| state.runnable());
    // SAFETY: the caller guarantees `output` is writable.
    unsafe { write_items(&ids, output, capacity) }
}

/// Subscribes a behaviour to a channel: 0 contacts, 1 destruction, 2 animation.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_runtime_subscribe(runtime: u64, channel: u32, id: u64) {
    if let Some(channel) = channel_of(channel) {
        with_runtime(runtime, (), |state| state.subscribe(channel, id));
    }
}

/// Writes the ids of the active subscribers of a channel and returns the full count.
///
/// # Safety
///
/// `output` must be valid for writes of `capacity` ids.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_runtime_listening(
    runtime: u64,
    channel: u32,
    output: *mut u64,
    capacity: usize,
) -> usize {
    let Some(channel) = channel_of(channel) else {
        return 0;
    };
    let ids = with_runtime(runtime, Vec::new(), |state| state.listening(channel));
    // SAFETY: the caller guarantees `output` is writable.
    unsafe { write_items(&ids, output, capacity) }
}

/// Removes a behaviour from every list of subscribers.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_runtime_forget(runtime: u64, id: u64) {
    with_runtime(runtime, (), |state| state.forget(id));
}

/// Removes a behaviour and its subscriptions.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_runtime_release(runtime: u64, id: u64) {
    with_runtime(runtime, (), |state| state.release(id));
}

/// Removes every behaviour and subscription.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_runtime_clear(runtime: u64) {
    with_runtime(runtime, (), Runtime::clear_behaviours);
}

/// Writes the ids of the behaviours that die with the entities queued for
/// destruction, latest first, and returns the full count.
///
/// # Safety
///
/// `output` must be valid for writes of `capacity` ids.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_runtime_doomed(
    runtime: u64,
    world: u64,
    output: *mut u64,
    capacity: usize,
) -> usize {
    let ids = with_runtime(runtime, Vec::new(), |state| {
        with_world(world, Vec::new(), |entities| state.doomed(entities))
    });
    // SAFETY: the caller guarantees `output` is writable.
    unsafe { write_items(&ids, output, capacity) }
}

/// Finds the behaviour implementing a component; zero when there is none.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_runtime_find_component(runtime: u64, high: u64, low: u64) -> u64 {
    with_runtime(runtime, 0, |state| {
        state.find_component((high, low)).unwrap_or(0)
    })
}

/// Writes the ids of the behaviours of a type on an entity and returns the full count.
///
/// # Safety
///
/// `kind` must be valid for reads of `kind_length` bytes and `output` for
/// writes of `capacity` ids.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_runtime_find(
    runtime: u64,
    entity: HandleC,
    kind: *const u8,
    kind_length: usize,
    output: *mut u64,
    capacity: usize,
) -> usize {
    // SAFETY: the caller guarantees `kind` is valid.
    let kind = String::from_utf8_lossy(unsafe { items(kind, kind_length) }).into_owned();
    let ids = with_runtime(runtime, Vec::new(), |state| {
        state.find(Handle::from(entity), &kind)
    });
    // SAFETY: the caller guarantees `output` is writable.
    unsafe { write_items(&ids, output, capacity) }
}

/// Queues a spawn request and returns its token.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_runtime_spawn(runtime: u64) -> u64 {
    with_runtime(runtime, 0, Runtime::request_spawn)
}

/// Takes the tokens waiting for the boundary, oldest first, and returns how many
/// there were; those past `capacity` are lost, so the caller sizes the buffer
/// with `voxel_runtime_pending_spawns` first.
///
/// # Safety
///
/// `output` must be valid for writes of `capacity` tokens.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_runtime_take_spawns(
    runtime: u64,
    output: *mut u64,
    capacity: usize,
) -> usize {
    let tokens = with_runtime(runtime, Vec::new(), Runtime::take_spawns);
    // SAFETY: the caller guarantees `output` is writable.
    unsafe { write_items(&tokens, output, capacity) }
}

/// How many tokens wait for the boundary.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_runtime_pending_spawns(runtime: u64) -> usize {
    with_runtime(runtime, 0, |state| state.pending_spawns())
}

/// Records what became of a request: state 1 succeeded, 2 failed.
///
/// # Safety
///
/// `message` must be valid for reads of `message_length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_runtime_resolve_spawn(
    runtime: u64,
    token: u64,
    state: u32,
    root: HandleC,
    message: *const u8,
    message_length: usize,
) {
    // SAFETY: the caller guarantees `message` is valid.
    let message = String::from_utf8_lossy(unsafe { items(message, message_length) }).into_owned();
    let outcome = Outcome {
        state: if state == 1 {
            SpawnState::Succeeded
        } else {
            SpawnState::Failed
        },
        root: Handle::from(root),
        message,
    };
    with_runtime(runtime, (), |runtime_state| {
        runtime_state.resolve_spawn(token, outcome);
    });
}

/// Reads what became of a request: writes its state (0 pending, 1 succeeded, 2
/// failed) and root, and its message to a buffer.
///
/// # Safety
///
/// `state` and `root` must be valid for writes, and `message` must satisfy the
/// contract of [`Buffer::fill`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_runtime_spawn_result(
    runtime: u64,
    token: u64,
    state: *mut u32,
    root: *mut HandleC,
    message: *mut Buffer,
) {
    let outcome = with_runtime(runtime, None, |current| Some(current.spawn_result(token)))
        .unwrap_or_else(|| Outcome {
            state: SpawnState::Failed,
            root: Handle::default(),
            message: "unknown spawn request".to_owned(),
        });
    // SAFETY: the caller guarantees the pointers are valid.
    unsafe {
        if let Some(state) = state.as_mut() {
            *state = match outcome.state {
                SpawnState::Pending => 0,
                SpawnState::Succeeded => 1,
                SpawnState::Failed => 2,
            };
        }
        if let Some(root) = root.as_mut() {
            *root = HandleC::from(outcome.root);
        }
        if let Some(message) = message.as_mut() {
            message.fill(outcome.message.as_bytes());
        }
    }
}

/// Forgets the spawn requests and results.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_runtime_clear_spawns(runtime: u64) {
    with_runtime(runtime, (), Runtime::clear_spawns);
}

/// Sets a flag: 0 loaded, 1 animating, 2 playing particles.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_runtime_set_flag(runtime: u64, flag: u32, value: u32) {
    with_runtime(runtime, (), |state| match flag {
        0 => state.set_loaded(value != 0),
        1 => state.set_animating(value != 0),
        2 => state.set_playing_particles(value != 0),
        _ => {}
    });
}

/// Reads a flag: 0 loaded, 1 animating, 2 playing particles.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_runtime_flag(runtime: u64, flag: u32) -> u32 {
    with_runtime(runtime, 0, |state| {
        u32::from(match flag {
            0 => state.loaded(),
            1 => state.animating(),
            2 => state.playing_particles(),
            _ => false,
        })
    })
}
