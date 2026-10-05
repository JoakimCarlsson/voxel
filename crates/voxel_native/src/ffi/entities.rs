//! The entity world calls: a world is named by a nonzero integer, never a
//! pointer, and the hierarchy, groups, destroy queue and transform cache stay
//! in Rust.
//!
//! Every pointer argument is to memory the caller owns, read or written during
//! the call and never kept. A fallible call returns a status: zero for success,
//! otherwise the exception class in the high byte (1 `std::out_of_range`, 2
//! `std::invalid_argument`) and the cause in the low byte, whose message
//! `voxel_entities_describe` writes. The changes a call causes (activity
//! changes, transforms to write, records to refresh) wait in the world until
//! the caller collects and reads them.

#![allow(
    unsafe_code,
    reason = "this module is where the caller's raw pointers become slices and references"
)]

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::slice;
use std::sync::{Mutex, PoisonError};

use voxel_math::Transform;
use voxel_scene::{Config, Effect, Error, Handle, Kind, Resolved, World};

use super::audio_types::{HandleC, TransformC};
use super::buffer::Buffer;
use super::registry::Registry;
use super::wire::Writer;

/// The status of a call that panicked.
const STATUS_PANIC: i32 = 0xFF00;

/// A world and what its latest calls left to read.
#[derive(Default)]
struct Entry {
    /// The entities.
    world: World,
    /// The activity changes collected by the latest `collect`.
    effects: Vec<Effect>,
    /// The entities whose records changed, collected the same way.
    touched: Vec<Handle>,
    /// The transforms the latest resolving call listed.
    resolved: Vec<Resolved>,
    /// The queued entities the latest `take_destroy_queue` returned.
    taken: Vec<Handle>,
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

/// Runs `action` on the entity world a token names; `fallback` when there is
/// none or the action panics.
pub(super) fn with_world<R>(token: u64, fallback: R, action: impl FnOnce(&World) -> R) -> R {
    with_entry(token, fallback, |entry| action(&entry.world))
}

/// The status of a refusal.
const fn status_of(error: Error) -> i32 {
    let class = match error.kind() {
        Kind::OutOfRange => 1,
        Kind::InvalidArgument => 2,
    };
    (class << 8) | error as i32
}

/// The status of a result.
fn status<T>(result: Result<T, Error>) -> i32 {
    match result {
        Ok(_) => 0,
        Err(error) => status_of(error),
    }
}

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

/// The text a pointer and length describe.
///
/// # Safety
///
/// Same as [`items`].
unsafe fn text_of(pointer: *const u8, length: usize) -> String {
    // SAFETY: guaranteed by the caller.
    String::from_utf8_lossy(unsafe { items(pointer, length) }).into_owned()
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

/// A transform from the caller's twelve floats.
///
/// # Safety
///
/// `value` must be valid for reads of one `TransformC`.
unsafe fn transform_of(value: *const TransformC) -> Option<Transform> {
    // SAFETY: guaranteed by the caller.
    unsafe { value.as_ref() }.map(|raw| Transform::from(*raw))
}

/// Mirrors `VoxelEntityResolved`: an entity and the global transform to write
/// to its consumers.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ResolvedC {
    /// The entity.
    pub entity: HandleC,
    /// Its global transform.
    pub global: TransformC,
}

/// Mirrors `VoxelEntityEffect`: an entity whose activity in the hierarchy changed.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct EffectC {
    /// The entity.
    pub entity: HandleC,
    /// Nonzero when it is now active in the hierarchy.
    pub active: u32,
}

/// Mirrors `VoxelEntityCollected`: what a `collect` left to read.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct CollectedC {
    /// The activity changes to read.
    pub effect_count: u32,
    /// The records to read.
    pub touched_count: u32,
    /// The revision of the group index.
    pub group_revision: u64,
    /// The revision of the destroy queue.
    pub queue_revision: u64,
}

/// Mirrors `VoxelEntityStats`: the work done since the last publish.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct StatsC {
    /// The dirty roots resolved.
    pub dirty: u64,
    /// The transforms marked stale.
    pub invalidated: u64,
    /// The transforms recomputed.
    pub resolved: u64,
    /// The transforms written to their consumers.
    pub synchronized: u64,
}

/// The sizes the C++ side asserts.
const _: () = assert!(size_of::<ResolvedC>() == 56);
/// The size of an effect.
const _: () = assert!(size_of::<EffectC>() == 12);
/// The size of the collected counts.
const _: () = assert!(size_of::<CollectedC>() == 24);
/// The size of the statistics.
const _: () = assert!(size_of::<StatsC>() == 32);

/// Writes a transform to its C layout.
fn transform_to_c(value: Transform) -> TransformC {
    TransformC {
        basis: [value.basis.x, value.basis.y, value.basis.z].map(voxel_math::Vec3::to_array),
        origin: value.origin.to_array(),
    }
}

impl From<Resolved> for ResolvedC {
    /// Writes a resolved transform to its C layout.
    fn from(value: Resolved) -> Self {
        Self {
            entity: HandleC::from(value.entity),
            global: transform_to_c(value.global),
        }
    }
}

/// Creates a world and returns its token; zero on failure.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_entities_world_create() -> u64 {
    catch_unwind(|| WORLDS.insert(Mutex::new(Entry::default()))).unwrap_or(0)
}

/// Destroys a world.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_entities_world_destroy(world: u64) {
    WORLDS.remove(world);
}

/// Writes the message of a status into a caller buffer.
///
/// # Safety
///
/// `message` must satisfy the contract of [`Buffer::fill`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_entities_describe(status: i32, message: *mut Buffer) {
    // SAFETY: the caller guarantees `message` is valid.
    let Some(message) = (unsafe { message.as_mut() }) else {
        return;
    };
    let errors = [
        Error::NotLive,
        Error::ParentNotLive,
        Error::EmptyName,
        Error::ParentInvalid,
        Error::Cycle,
        Error::EmptyGroup,
    ];
    let text = errors
        .iter()
        .find(|error| status_of(**error) == status)
        .map_or("entity call failed", |error| error.message());
    // SAFETY: the caller guarantees `message` is writable for its capacity.
    unsafe { message.fill(text.as_bytes()) };
}

/// Creates an entity; on success writes its handle to `created`.
///
/// # Safety
///
/// `name` must be valid for reads of `name_length` bytes, `transform` for one
/// `TransformC` and `created` for writes of one handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_entities_create(
    world: u64,
    name: *const u8,
    name_length: usize,
    transform: *const TransformC,
    parent: HandleC,
    active: u32,
    created: *mut HandleC,
) -> i32 {
    // SAFETY: the caller guarantees the pointers are valid.
    let (name, transform) = unsafe { (text_of(name, name_length), transform_of(transform)) };
    let Some(transform) = transform else {
        return STATUS_PANIC;
    };
    let config = Config {
        name,
        transform,
        parent: Handle::from(parent),
        active: active != 0,
    };
    with_entry(world, STATUS_PANIC, |entry| {
        match entry.world.create(config) {
            Ok(handle) => {
                // SAFETY: the caller guarantees `created` is writable.
                if let Some(out) = unsafe { created.as_mut() } {
                    *out = HandleC::from(handle);
                }
                0
            }
            Err(error) => status_of(error),
        }
    })
}

/// Removes an entity whose children and components are already gone.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_entities_remove(world: u64, entity: HandleC) -> i32 {
    with_entry(world, STATUS_PANIC, |entry| {
        status(entry.world.remove(Handle::from(entity)))
    })
}

/// Renames an entity.
///
/// # Safety
///
/// `name` must be valid for reads of `name_length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_entities_set_name(
    world: u64,
    entity: HandleC,
    name: *const u8,
    name_length: usize,
) -> i32 {
    // SAFETY: the caller guarantees `name` is valid.
    let name = unsafe { text_of(name, name_length) };
    with_entry(world, STATUS_PANIC, |entry| {
        status(entry.world.set_name(Handle::from(entity), name))
    })
}

/// Sets the local transform of an entity; the caller updates its own copy.
///
/// # Safety
///
/// `transform` must be valid for reads of one `TransformC`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_entities_set_transform(
    world: u64,
    entity: HandleC,
    transform: *const TransformC,
) -> i32 {
    // SAFETY: the caller guarantees `transform` is valid.
    let Some(transform) = (unsafe { transform_of(transform) }) else {
        return STATUS_PANIC;
    };
    with_entry(world, STATUS_PANIC, |entry| {
        status(entry.world.set_transform(Handle::from(entity), transform))
    })
}

/// Sets the transform of an entity so that its global transform becomes
/// `global`; writes the local transform it now has to `local`.
///
/// # Safety
///
/// `global` must be valid for reads of one `TransformC` and `local` for writes
/// of one.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_entities_set_global_transform(
    world: u64,
    entity: HandleC,
    global: *const TransformC,
    local: *mut TransformC,
) -> i32 {
    // SAFETY: the caller guarantees `global` is valid.
    let Some(global) = (unsafe { transform_of(global) }) else {
        return STATUS_PANIC;
    };
    with_entry(world, STATUS_PANIC, |entry| {
        match entry
            .world
            .set_global_transform(Handle::from(entity), global)
        {
            Ok(value) => {
                // SAFETY: the caller guarantees `local` is writable.
                if let Some(out) = unsafe { local.as_mut() } {
                    *out = transform_to_c(value);
                }
                0
            }
            Err(error) => status_of(error),
        }
    })
}

/// Writes the global transform of an entity to `global`.
///
/// # Safety
///
/// `global` must be valid for writes of one `TransformC`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_entities_global_transform(
    world: u64,
    entity: HandleC,
    global: *mut TransformC,
) -> i32 {
    with_entry(world, STATUS_PANIC, |entry| {
        match entry.world.global_transform(Handle::from(entity)) {
            Ok(value) => {
                // SAFETY: the caller guarantees `global` is writable.
                if let Some(out) = unsafe { global.as_mut() } {
                    *out = transform_to_c(value);
                }
                0
            }
            Err(error) => status_of(error),
        }
    })
}

/// Moves an entity under a parent, keeping its global transform when asked.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_entities_reparent(
    world: u64,
    entity: HandleC,
    parent: HandleC,
    keep_global: u32,
) -> i32 {
    with_entry(world, STATUS_PANIC, |entry| {
        status(
            entry
                .world
                .reparent(Handle::from(entity), Handle::from(parent), keep_global != 0),
        )
    })
}

/// Sets whether an entity itself is active.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_entities_set_active(world: u64, entity: HandleC, active: u32) -> i32 {
    with_entry(world, STATUS_PANIC, |entry| {
        status(entry.world.set_active(Handle::from(entity), active != 0))
    })
}

/// Adds an entity to a group (`join` nonzero) or removes it from one.
///
/// # Safety
///
/// `group` must be valid for reads of `group_length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_entities_set_group(
    world: u64,
    entity: HandleC,
    group: *const u8,
    group_length: usize,
    join: u32,
) -> i32 {
    // SAFETY: the caller guarantees `group` is valid.
    let group = unsafe { text_of(group, group_length) };
    with_entry(world, STATUS_PANIC, |entry| {
        let entity = Handle::from(entity);
        if join != 0 {
            status(entry.world.join_group(entity, &group))
        } else {
            status(entry.world.leave_group(entity, &group))
        }
    })
}

/// Copies the groups and activity of one entity to another.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_entities_inherit_state(
    world: u64,
    source: HandleC,
    target: HandleC,
) -> i32 {
    with_entry(world, STATUS_PANIC, |entry| {
        status(
            entry
                .world
                .inherit_state(Handle::from(source), Handle::from(target)),
        )
    })
}

/// Finds an entity by a path of names below a root; writes the invalid handle
/// when there is none.
///
/// # Safety
///
/// `path` must be valid for reads of `path_length` bytes and `found` for
/// writes of one handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_entities_find(
    world: u64,
    root: HandleC,
    path: *const u8,
    path_length: usize,
    found: *mut HandleC,
) -> i32 {
    // SAFETY: the caller guarantees `path` is valid.
    let path = unsafe { text_of(path, path_length) };
    with_entry(world, STATUS_PANIC, |entry| {
        match entry.world.find(Handle::from(root), &path) {
            Ok(handle) => {
                // SAFETY: the caller guarantees `found` is writable.
                if let Some(out) = unsafe { found.as_mut() } {
                    *out = HandleC::from(handle);
                }
                0
            }
            Err(error) => status_of(error),
        }
    })
}

/// Queues an entity for destruction; `newly` is nonzero when it was not queued.
///
/// # Safety
///
/// `newly` must be valid for writes of one `u32`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_entities_queue_destroy(
    world: u64,
    entity: HandleC,
    newly: *mut u32,
) -> i32 {
    with_entry(world, STATUS_PANIC, |entry| {
        match entry.world.queue_destroy(Handle::from(entity)) {
            Ok(queued) => {
                // SAFETY: the caller guarantees `newly` is writable.
                if let Some(out) = unsafe { newly.as_mut() } {
                    *out = u32::from(queued);
                }
                0
            }
            Err(error) => status_of(error),
        }
    })
}

/// Empties the destroy queue into the world's outbox, sorted by entity index,
/// and returns how many entities it holds.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_entities_take_destroy_queue(world: u64) -> usize {
    with_entry(world, 0, |entry| {
        entry.taken = entry.world.take_destroy_queue();
        entry.taken.len()
    })
}

/// Reads a list of handles: 0 the destroy queue, 1 the entities the latest
/// `take_destroy_queue` returned. Returns the full length.
///
/// # Safety
///
/// `output` must be valid for writes of `capacity` handles.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_entities_read_handles(
    world: u64,
    kind: u32,
    output: *mut HandleC,
    capacity: usize,
) -> usize {
    with_entry(world, 0, |entry| {
        let source = if kind == 0 {
            entry.world.destroy_queue()
        } else {
            entry.taken.as_slice()
        };
        let list: Vec<HandleC> = source.iter().copied().map(HandleC::from).collect();
        // SAFETY: the caller guarantees `output` holds `capacity` handles.
        unsafe { write_items(&list, output, capacity) }
    })
}

/// Moves the activity changes and the changed records into the outbox and
/// reports how many there are and the revisions of the lists callers mirror.
///
/// # Safety
///
/// `collected` must be valid for writes of one `CollectedC`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_entities_collect(world: u64, collected: *mut CollectedC) {
    with_entry(world, (), |entry| {
        entry.effects = entry.world.take_effects();
        entry.touched = entry.world.take_touched();
        let counts = CollectedC {
            effect_count: u32::try_from(entry.effects.len()).unwrap_or(u32::MAX),
            touched_count: u32::try_from(entry.touched.len()).unwrap_or(u32::MAX),
            group_revision: entry.world.group_revision(),
            queue_revision: entry.world.queue_revision(),
        };
        // SAFETY: the caller guarantees `collected` is writable.
        if let Some(out) = unsafe { collected.as_mut() } {
            *out = counts;
        }
    });
}

/// Reads the activity changes the latest `collect` found; returns the full count.
///
/// # Safety
///
/// `output` must be valid for writes of `capacity` effects.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_entities_read_effects(
    world: u64,
    output: *mut EffectC,
    capacity: usize,
) -> usize {
    with_entry(world, 0, |entry| {
        let list: Vec<EffectC> = entry
            .effects
            .iter()
            .map(|effect| EffectC {
                entity: HandleC::from(effect.entity),
                active: u32::from(effect.active),
            })
            .collect();
        // SAFETY: the caller guarantees `output` holds `capacity` effects.
        unsafe { write_items(&list, output, capacity) }
    })
}

/// Reads the handles of the records the latest `collect` found changed;
/// returns the full count.
///
/// # Safety
///
/// `output` must be valid for writes of `capacity` handles.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_entities_read_touched(
    world: u64,
    output: *mut HandleC,
    capacity: usize,
) -> usize {
    with_entry(world, 0, |entry| {
        let list: Vec<HandleC> = entry.touched.iter().copied().map(HandleC::from).collect();
        // SAFETY: the caller guarantees `output` holds `capacity` handles.
        unsafe { write_items(&list, output, capacity) }
    })
}

/// Writes the record of an entity: its name, local transform, parent, children,
/// groups and the two activity flags, in the layout `entity_world.cpp` reads.
/// Returns zero on success, one when the entity is not live and two when the
/// buffer is too small, in which case its length is the size needed.
///
/// # Safety
///
/// `output` must satisfy the contract of [`Buffer::fill`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_entities_read_entity(
    world: u64,
    entity: HandleC,
    output: *mut Buffer,
) -> i32 {
    // SAFETY: the caller guarantees `output` is valid.
    let Some(output) = (unsafe { output.as_mut() }) else {
        return STATUS_PANIC;
    };
    with_entry(world, STATUS_PANIC, |entry| {
        let Some(value) = entry.world.get(Handle::from(entity)) else {
            return 1;
        };
        let mut out = Writer::default();
        let encoded = (|| -> Result<(), String> {
            out.str(&value.name)?;
            out.transform(&value.transform);
            out.u32(value.parent.index);
            out.u32(value.parent.generation);
            out.len(value.children.len())?;
            for child in &value.children {
                out.u32(child.index);
                out.u32(child.generation);
            }
            out.len(value.groups.len())?;
            for group in &value.groups {
                out.str(group)?;
            }
            out.bool(value.active);
            out.bool(value.active_in_hierarchy);
            Ok(())
        })();
        if encoded.is_err() {
            return STATUS_PANIC;
        }
        // SAFETY: the caller guarantees `output` is writable for its capacity.
        if unsafe { output.fill(&out.bytes) } {
            0
        } else {
            2
        }
    })
}

/// Writes the groups: a count, then per group its name, a member count and the
/// members. Returns zero on success and two when the buffer is too small.
///
/// # Safety
///
/// `output` must satisfy the contract of [`Buffer::fill`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_entities_read_groups(world: u64, output: *mut Buffer) -> i32 {
    // SAFETY: the caller guarantees `output` is valid.
    let Some(output) = (unsafe { output.as_mut() }) else {
        return STATUS_PANIC;
    };
    with_entry(world, STATUS_PANIC, |entry| {
        let mut out = Writer::default();
        let names = entry.world.group_names();
        let encoded = (|| -> Result<(), String> {
            out.len(names.len())?;
            for name in names {
                out.str(name)?;
                let members = entry.world.group_members(name);
                out.len(members.len())?;
                for member in members {
                    out.u32(member.index);
                    out.u32(member.generation);
                }
            }
            Ok(())
        })();
        if encoded.is_err() {
            return STATUS_PANIC;
        }
        // SAFETY: the caller guarantees `output` is writable for its capacity.
        if unsafe { output.fill(&out.bytes) } {
            0
        } else {
            2
        }
    })
}

/// Resolves every dirty subtree into the outbox, in the order the transforms
/// are to be written, and returns how many there are.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_entities_resolve(world: u64) -> usize {
    with_entry(world, 0, |entry| {
        entry.resolved = entry.world.resolve_transforms();
        entry.resolved.len()
    })
}

/// Lists an entity and its descendants with the global transforms derived from
/// `global` into the outbox, and returns how many there are.
///
/// # Safety
///
/// `global` must be valid for reads of one `TransformC`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_entities_render_subtree(
    world: u64,
    entity: HandleC,
    global: *const TransformC,
) -> usize {
    // SAFETY: the caller guarantees `global` is valid.
    let Some(global) = (unsafe { transform_of(global) }) else {
        return 0;
    };
    with_entry(world, 0, |entry| {
        entry.resolved = entry.world.render_subtree(Handle::from(entity), global);
        entry.resolved.len()
    })
}

/// Sets the global transform of an entity as a simulated body moved it and
/// lists its subtree into the outbox, writing the local transform the entity
/// now has to `local`; returns the count, or a negative status when the entity
/// is not live.
///
/// # Safety
///
/// `global` must be valid for reads of one `TransformC` and `local` for writes
/// of one.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_entities_apply_body_pose(
    world: u64,
    entity: HandleC,
    global: *const TransformC,
    local: *mut TransformC,
) -> i64 {
    // SAFETY: the caller guarantees `global` is valid.
    let Some(global) = (unsafe { transform_of(global) }) else {
        return -i64::from(STATUS_PANIC);
    };
    with_entry(world, -i64::from(STATUS_PANIC), |entry| {
        match entry.world.apply_body_pose(Handle::from(entity), global) {
            Ok((list, value)) => {
                // SAFETY: the caller guarantees `local` is writable.
                if let Some(out) = unsafe { local.as_mut() } {
                    *out = transform_to_c(value);
                }
                entry.resolved = list;
                i64::try_from(entry.resolved.len()).unwrap_or(i64::MAX)
            }
            Err(error) => -i64::from(status_of(error)),
        }
    })
}

/// Reads the transforms the latest resolving call listed; returns the full count.
///
/// # Safety
///
/// `output` must be valid for writes of `capacity` entries.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_entities_read_resolved(
    world: u64,
    output: *mut ResolvedC,
    capacity: usize,
) -> usize {
    with_entry(world, 0, |entry| {
        let copied = entry.resolved.len().min(capacity);
        if copied > 0 && !output.is_null() {
            // SAFETY: the caller guarantees `output` holds `capacity` entries.
            let out = unsafe { slice::from_raw_parts_mut(output, copied) };
            for (slot, value) in out.iter_mut().zip(&entry.resolved) {
                *slot = ResolvedC::from(*value);
            }
        }
        entry.resolved.len()
    })
}

/// Takes the counters gathered since the last call and resets them.
///
/// # Safety
///
/// `stats` must be valid for writes of one `StatsC`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_entities_publish_stats(world: u64, stats: *mut StatsC) {
    with_entry(world, (), |entry| {
        let published = entry.world.publish_stats();
        let counts = StatsC {
            dirty: u64::try_from(published.dirty).unwrap_or(u64::MAX),
            invalidated: published.invalidated,
            resolved: published.resolved,
            synchronized: published.synchronized,
        };
        // SAFETY: the caller guarantees `stats` is writable.
        if let Some(out) = unsafe { stats.as_mut() } {
            *out = counts;
        }
    });
}
