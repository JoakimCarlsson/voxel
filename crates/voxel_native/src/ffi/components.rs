//! The component bookkeeping calls: a scene's table of the components of each
//! entity, the owner of each component, the change log and the counter that
//! names generated entities are named by a nonzero integer, never a pointer.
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

use voxel_math::{Quat, Transform, Vec3};
use voxel_scene::{Change, ComponentKind, ComponentRef, Components, Handle, KINDS};

use super::audio_types::HandleC;
use super::registry::Registry;

/// Every table.
static TABLES: Registry<Mutex<Components>> = Registry::new();

const _: () = {
    assert!(size_of::<Change>() == 40);
    assert!(size_of::<ComponentRef>() == 12);
    assert!(std::mem::offset_of!(Change, entity) == 12);
    assert!(std::mem::offset_of!(Change, component) == 28);
};

/// The kind a number names.
const fn kind_of(value: u32) -> Option<ComponentKind> {
    Some(match value {
        0 => ComponentKind::Camera,
        1 => ComponentKind::VoxelGrid,
        2 => ComponentKind::VoxelBody,
        3 => ComponentKind::DirectionalLight,
        4 => ComponentKind::PointLight,
        5 => ComponentKind::SpotLight,
        6 => ComponentKind::RigidBody,
        7 => ComponentKind::StaticBody,
        8 => ComponentKind::AudioSource,
        9 => ComponentKind::AudioListener,
        10 => ComponentKind::AudioZone,
        11 => ComponentKind::AnimationPlayer,
        12 => ComponentKind::ParticleEmitter,
        _ => return None,
    })
}

/// Runs `action` on the table a token names; `fallback` when there is none or
/// the action panics.
fn with_table<R>(token: u64, fallback: R, action: impl FnOnce(&mut Components) -> R) -> R {
    let Some(entry) = TABLES.get(token) else {
        return fallback;
    };
    let mut table = entry.lock().unwrap_or_else(PoisonError::into_inner);
    catch_unwind(AssertUnwindSafe(|| action(&mut table))).unwrap_or(fallback)
}

/// Runs `action` on the table with the kind a number names.
fn with_kind<R>(
    token: u64,
    kind: u32,
    fallback: R,
    action: impl FnOnce(&mut Components, ComponentKind) -> R,
) -> R {
    let Some(kind) = kind_of(kind) else {
        return fallback;
    };
    with_table(token, fallback, |table| action(table, kind))
}

/// Creates a table and returns its token; zero on failure.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_components_create() -> u64 {
    catch_unwind(|| TABLES.insert(Mutex::new(Components::new()))).unwrap_or(0)
}

/// Destroys a table.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_components_destroy(table: u64) {
    TABLES.remove(table);
}

/// Starts tracking an entity.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_components_add_entity(table: u64, entity: HandleC) {
    with_table(table, (), |components| components.add_entity(entity.into()));
}

/// Stops tracking an entity.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_components_remove_entity(table: u64, entity: HandleC) {
    with_table(table, (), |components| {
        components.remove_entity(entity.into());
    });
}

/// Writes every component of an entity, one handle per kind; returns nonzero
/// when the entity is tracked.
///
/// # Safety
///
/// `handles` must be valid for writes of one handle per kind.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_components_all(
    table: u64,
    entity: HandleC,
    handles: *mut HandleC,
) -> u32 {
    with_table(table, 0, |components| {
        let Some(all) = components.all(entity.into()) else {
            return 0;
        };
        if !handles.is_null() {
            // SAFETY: guaranteed by the caller.
            let target = unsafe { slice::from_raw_parts_mut(handles, KINDS) };
            for (slot, handle) in target.iter_mut().zip(all) {
                *slot = handle.into();
            }
        }
        1
    })
}

/// Reads the component of a kind an entity has; nonzero when the entity is
/// tracked.
///
/// # Safety
///
/// `handle` must be valid for a write of one handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_components_get(
    table: u64,
    entity: HandleC,
    kind: u32,
    handle: *mut HandleC,
) -> u32 {
    with_kind(table, kind, 0, |components, kind| {
        let Some(found) = components.get(entity.into(), kind) else {
            return 0;
        };
        // SAFETY: guaranteed by the caller.
        if let Some(target) = unsafe { handle.as_mut() } {
            *target = found.into();
        }
        1
    })
}

/// Sets the component of a kind an entity has; nonzero when the entity is
/// tracked.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_components_set(
    table: u64,
    entity: HandleC,
    kind: u32,
    handle: HandleC,
) -> u32 {
    with_kind(table, kind, 0, |components, kind| {
        u32::from(components.set(entity.into(), kind, handle.into()))
    })
}

/// Clears the component of a kind an entity has when it is the given one.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_components_clear_if(
    table: u64,
    entity: HandleC,
    kind: u32,
    handle: HandleC,
) {
    with_kind(table, kind, (), |components, kind| {
        components.clear_if(entity.into(), kind, handle.into());
    });
}

/// Records the owner of a component.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_components_set_owner(
    table: u64,
    kind: u32,
    component: HandleC,
    owner: HandleC,
) {
    with_kind(table, kind, (), |components, kind| {
        components.set_owner(kind, component.into(), owner.into());
    });
}

/// Forgets the owner of a component.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_components_clear_owner(table: u64, kind: u32, component: HandleC) {
    with_kind(table, kind, (), |components, kind| {
        components.clear_owner(kind, component.into());
    });
}

/// The owner of a component; an invalid handle when it is unknown.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_components_owner(table: u64, kind: u32, component: HandleC) -> HandleC {
    with_kind(
        table,
        kind,
        HandleC::from(Handle::default()),
        |components, kind| components.owner(kind, component.into()).into(),
    )
}

/// Appends a numbered entry to the change log.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_components_record(
    table: u64,
    kind: u8,
    entity: HandleC,
    related: HandleC,
    component_kind: u8,
    component: HandleC,
) {
    with_table(table, (), |components| {
        components.record(
            kind,
            entity.into(),
            related.into(),
            ComponentRef {
                kind: component_kind,
                index: component.index,
                generation: component.generation,
            },
        );
    });
}

/// Writes the change log, as many entries as fit, and returns how many there
/// are.
///
/// # Safety
///
/// `changes` must be valid for writes of `capacity` entries.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_components_changes(
    table: u64,
    changes: *mut Change,
    capacity: usize,
) -> usize {
    with_table(table, 0, |components| {
        let all = components.changes();
        if !changes.is_null() {
            // SAFETY: guaranteed by the caller.
            let target = unsafe { slice::from_raw_parts_mut(changes, capacity) };
            for (slot, change) in target.iter_mut().zip(all) {
                *slot = *change;
            }
        }
        all.len()
    })
}

/// Empties the change log.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_components_clear_changes(table: u64) {
    with_table(table, (), Components::clear_changes);
}

/// The revision of the change log.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_components_revision(table: u64) -> u64 {
    with_table(table, 0, |components| components.revision())
}

/// The number of the latest change.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_components_sequence(table: u64) -> u64 {
    with_table(table, 0, |components| components.sequence())
}

/// The next number for naming a generated entity.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_components_next_name(table: u64) -> u64 {
    with_table(table, 0, Components::next_name)
}

/// Records the latest pose of a rigid body.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_components_record_pose(
    table: u64,
    body: HandleC,
    position: Vec3,
    rotation: Quat,
) {
    with_table(table, (), |components| {
        components.record_pose(body.into(), position, rotation);
    });
}

/// Forgets the poses of a rigid body.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_components_clear_pose(table: u64, body: HandleC) {
    with_table(table, (), |components| components.clear_pose(body.into()));
}

/// Writes the transform at a fraction of the way between the two latest poses of
/// a rigid body; nonzero when poses are recorded.
///
/// # Safety
///
/// `transform` must be valid for a write of one transform.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_components_interpolated_pose(
    table: u64,
    body: HandleC,
    fraction: f32,
    transform: *mut Transform,
) -> u32 {
    with_table(table, 0, |components| {
        let Some(found) = components.interpolated_pose(body.into(), fraction) else {
            return 0;
        };
        // SAFETY: guaranteed by the caller.
        if let Some(target) = unsafe { transform.as_mut() } {
            *target = found;
        }
        1
    })
}
