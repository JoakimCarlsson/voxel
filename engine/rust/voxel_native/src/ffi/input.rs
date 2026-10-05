//! The input calls: an action map and the device state evaluated against it,
//! each named by a nonzero integer token.
//!
//! Keys, mouse buttons and the mouse mode are the caller's `u8` codes; the map
//! is told how many of each exist. Calls that can be refused return a status:
//! 0 accepted, 1 empty action, 2 invalid key, 3 invalid strength, 4 invalid
//! button, 5 unknown action.

#![allow(
    unsafe_code,
    reason = "this module is where the caller's raw pointers become slices and references"
)]

use std::slice;
use std::sync::{Arc, Mutex, PoisonError};

use voxel_input::{ActionError, BindError, Map, State};

use super::registry::Registry;

/// A device state and the map it reads.
struct Device {
    /// The map the state is evaluated against.
    map: Arc<Mutex<Map>>,
    /// The state.
    state: Mutex<State>,
}

/// Every action map.
static MAPS: Registry<Mutex<Map>> = Registry::new();

/// Every device state.
static DEVICES: Registry<Device> = Registry::new();

/// The status of a refused binding.
const fn bind_status(error: BindError) -> u32 {
    match error {
        BindError::EmptyAction => 1,
        BindError::InvalidKey => 2,
        BindError::InvalidStrength => 3,
        BindError::InvalidButton => 4,
    }
}

/// The status of a refused press.
const fn action_status(error: ActionError) -> u32 {
    match error {
        ActionError::InvalidStrength => 3,
        ActionError::UnknownAction => 5,
    }
}

/// The text behind a pointer, repaired where it is not UTF-8.
///
/// # Safety
///
/// `data` must be readable for `length` bytes when it is not null.
unsafe fn name(data: *const u8, length: usize) -> String {
    if data.is_null() || length == 0 {
        return String::new();
    }
    // SAFETY: the caller guarantees `data` is readable for `length` bytes.
    String::from_utf8_lossy(unsafe { slice::from_raw_parts(data, length) }).into_owned()
}

/// Runs `action` on the map a token names; `fallback` when there is none.
fn with_map<R>(token: u64, fallback: R, action: impl FnOnce(&mut Map) -> R) -> R {
    MAPS.get(token).map_or(fallback, |entry| {
        action(&mut entry.lock().unwrap_or_else(PoisonError::into_inner))
    })
}

/// Runs `action` on a device state and its map; `fallback` when there is none.
fn with_device<R>(token: u64, fallback: R, action: impl FnOnce(&Map, &mut State) -> R) -> R {
    DEVICES.get(token).map_or(fallback, |entry| {
        let map = entry.map.lock().unwrap_or_else(PoisonError::into_inner);
        let mut state = entry.state.lock().unwrap_or_else(PoisonError::into_inner);
        action(&map, &mut state)
    })
}

/// Creates an empty action map for the given number of key and mouse button
/// codes.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_input_map_create(key_count: usize, button_count: usize) -> u64 {
    MAPS.insert(Mutex::new(Map::new(key_count, button_count)))
}

/// Copies an action map.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_input_map_clone(map: u64) -> u64 {
    MAPS.get(map).map_or(0, |entry| {
        let copy = entry.lock().unwrap_or_else(PoisonError::into_inner).clone();
        MAPS.insert(Mutex::new(copy))
    })
}

/// Replaces the contents of an action map with those of another.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_input_map_assign(target: u64, source: u64) {
    let Some(copy) = MAPS
        .get(source)
        .map(|entry| entry.lock().unwrap_or_else(PoisonError::into_inner).clone())
    else {
        return;
    };
    with_map(target, (), |map| *map = copy);
}

/// Drops an action map.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_input_map_destroy(map: u64) {
    MAPS.remove(map);
}

/// Registers an action.
///
/// # Safety
///
/// `action` must be readable for `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_input_map_add_action(
    map: u64,
    action: *const u8,
    length: usize,
) -> u32 {
    // SAFETY: the caller guarantees `action` is readable for `length` bytes.
    let action = unsafe { name(action, length) };
    with_map(map, 0, |map| {
        map.add_action(&action).map_or_else(bind_status, |()| 0)
    })
}

/// Removes an action and its bindings.
///
/// # Safety
///
/// `action` must be readable for `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_input_map_erase_action(map: u64, action: *const u8, length: usize) {
    // SAFETY: the caller guarantees `action` is readable for `length` bytes.
    let action = unsafe { name(action, length) };
    with_map(map, (), |map| map.erase_action(&action));
}

/// Removes every binding of an action.
///
/// # Safety
///
/// `action` must be readable for `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_input_map_clear_bindings(
    map: u64,
    action: *const u8,
    length: usize,
) {
    // SAFETY: the caller guarantees `action` is readable for `length` bytes.
    let action = unsafe { name(action, length) };
    with_map(map, (), |map| map.clear_bindings(&action));
}

/// Binds a key to an action.
///
/// # Safety
///
/// `action` must be readable for `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_input_map_bind_key(
    map: u64,
    action: *const u8,
    length: usize,
    key: u32,
    strength: f32,
) -> u32 {
    // SAFETY: the caller guarantees `action` is readable for `length` bytes.
    let action = unsafe { name(action, length) };
    with_map(map, 0, |map| {
        map.bind_key(&action, key as usize, strength)
            .map_or_else(bind_status, |()| 0)
    })
}

/// Binds a mouse button to an action.
///
/// # Safety
///
/// `action` must be readable for `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_input_map_bind_mouse_button(
    map: u64,
    action: *const u8,
    length: usize,
    button: u32,
    strength: f32,
) -> u32 {
    // SAFETY: the caller guarantees `action` is readable for `length` bytes.
    let action = unsafe { name(action, length) };
    with_map(map, 0, |map| {
        map.bind_mouse_button(&action, button as usize, strength)
            .map_or_else(bind_status, |()| 0)
    })
}

/// Whether an action is registered.
///
/// # Safety
///
/// `action` must be readable for `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_input_map_has_action(
    map: u64,
    action: *const u8,
    length: usize,
) -> u32 {
    // SAFETY: the caller guarantees `action` is readable for `length` bytes.
    let action = unsafe { name(action, length) };
    with_map(map, 0, |map| u32::from(map.has_action(&action)))
}

/// Creates the device state of a map; zero when the map does not exist. The
/// map must outlive the state.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_input_create(map: u64) -> u64 {
    MAPS.get(map).map_or(0, |shared| {
        let state = State::new(&shared.lock().unwrap_or_else(PoisonError::into_inner));
        DEVICES.insert(Device {
            map: shared,
            state: Mutex::new(state),
        })
    })
}

/// Drops a device state.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_input_destroy(input: u64) {
    DEVICES.remove(input);
}

/// The strength of an action, 0 if unknown.
///
/// # Safety
///
/// `action` must be readable for `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_input_action_strength(
    input: u64,
    action: *const u8,
    length: usize,
) -> f32 {
    // SAFETY: the caller guarantees `action` is readable for `length` bytes.
    let action = unsafe { name(action, length) };
    with_device(input, 0.0, |_, state| state.action_strength(&action))
}

/// Whether an action became pressed this frame or fixed step.
///
/// # Safety
///
/// `action` must be readable for `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_input_action_just_pressed(
    input: u64,
    action: *const u8,
    length: usize,
) -> u32 {
    // SAFETY: the caller guarantees `action` is readable for `length` bytes.
    let action = unsafe { name(action, length) };
    with_device(input, 0, |_, state| {
        u32::from(state.is_action_just_pressed(&action))
    })
}

/// Whether an action was released this frame or fixed step.
///
/// # Safety
///
/// `action` must be readable for `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_input_action_just_released(
    input: u64,
    action: *const u8,
    length: usize,
) -> u32 {
    // SAFETY: the caller guarantees `action` is readable for `length` bytes.
    let action = unsafe { name(action, length) };
    with_device(input, 0, |_, state| {
        u32::from(state.is_action_just_released(&action))
    })
}

/// Presses an action programmatically.
///
/// # Safety
///
/// `action` must be readable for `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_input_action_press(
    input: u64,
    action: *const u8,
    length: usize,
    strength: f32,
) -> u32 {
    // SAFETY: the caller guarantees `action` is readable for `length` bytes.
    let action = unsafe { name(action, length) };
    with_device(input, 0, |map, state| {
        state
            .action_press(map, &action, strength)
            .map_or_else(action_status, |()| 0)
    })
}

/// Clears an action's injected strength.
///
/// # Safety
///
/// `action` must be readable for `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_input_action_release(input: u64, action: *const u8, length: usize) {
    // SAFETY: the caller guarantees `action` is readable for `length` bytes.
    let action = unsafe { name(action, length) };
    with_device(input, (), |map, state| state.action_release(map, &action));
}

/// Whether a key is held.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_input_key_pressed(input: u64, key: u32) -> u32 {
    with_device(input, 0, |_, state| {
        u32::from(state.is_key_pressed(key as usize))
    })
}

/// Whether a mouse button is held.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_input_mouse_button_pressed(input: u64, button: u32) -> u32 {
    with_device(input, 0, |_, state| {
        u32::from(state.is_mouse_button_pressed(button as usize))
    })
}

/// Writes the cursor position in pixels.
///
/// # Safety
///
/// `out` must be writable for two floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_input_mouse_position(input: u64, out: *mut f32) {
    let value = with_device(input, [0.0; 2], |_, state| state.mouse_position());
    // SAFETY: the caller guarantees `out` is writable for two floats.
    unsafe { out.copy_from_nonoverlapping(value.as_ptr(), 2) };
}

/// Writes the cursor position in normalized device coordinates.
///
/// # Safety
///
/// `out` must be writable for two floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_input_mouse_position_ndc(input: u64, out: *mut f32) {
    let value = with_device(input, [0.0; 2], |_, state| state.mouse_position_ndc());
    // SAFETY: the caller guarantees `out` is writable for two floats.
    unsafe { out.copy_from_nonoverlapping(value.as_ptr(), 2) };
}

/// Writes the cursor movement of this frame.
///
/// # Safety
///
/// `out` must be writable for two floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_input_mouse_delta(input: u64, out: *mut f32) {
    let value = with_device(input, [0.0; 2], |_, state| state.mouse_delta());
    // SAFETY: the caller guarantees `out` is writable for two floats.
    unsafe { out.copy_from_nonoverlapping(value.as_ptr(), 2) };
}

/// Writes the wheel scroll of this frame.
///
/// # Safety
///
/// `out` must be writable for two floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_input_mouse_wheel(input: u64, out: *mut f32) {
    let value = with_device(input, [0.0; 2], |_, state| state.mouse_wheel());
    // SAFETY: the caller guarantees `out` is writable for two floats.
    unsafe { out.copy_from_nonoverlapping(value.as_ptr(), 2) };
}

/// Sets the requested mouse mode.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_input_set_mouse_mode(input: u64, mode: u32) {
    with_device(input, (), |_, state| {
        state.set_mouse_mode(u8::try_from(mode).unwrap_or(0));
    });
}

/// The requested mouse mode.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_input_mouse_mode(input: u64) -> u32 {
    with_device(input, 0, |_, state| u32::from(state.mouse_mode()))
}

/// Starts a frame.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_input_begin_frame(input: u64) {
    with_device(input, (), |_, state| state.begin_frame());
}

/// Marks the start of a fixed step.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_input_begin_step(input: u64) {
    with_device(input, (), |_, state| state.begin_step());
}

/// Marks the end of a fixed step.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_input_end_step(input: u64) {
    with_device(input, (), |_, state| state.end_step());
}

/// Records a key state change.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_input_set_key(input: u64, key: u32, pressed: u32) {
    with_device(input, (), |map, state| {
        state.set_key(map, key as usize, pressed != 0);
    });
}

/// Records a mouse button state change.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_input_set_mouse_button(input: u64, button: u32, pressed: u32) {
    with_device(input, (), |map, state| {
        state.set_mouse_button(map, button as usize, pressed != 0);
    });
}

/// Records the cursor position.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_input_set_mouse_position(input: u64, x: f32, y: f32) {
    with_device(input, (), |_, state| state.set_mouse_position([x, y]));
}

/// Records the viewport size.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_input_set_viewport_size(input: u64, width: f32, height: f32) {
    with_device(input, (), |_, state| {
        state.set_viewport_size([width, height])
    });
}

/// Accumulates cursor movement.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_input_add_mouse_delta(input: u64, x: f32, y: f32) {
    with_device(input, (), |_, state| state.add_mouse_delta([x, y]));
}

/// Accumulates wheel scroll.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_input_add_wheel(input: u64, x: f32, y: f32) {
    with_device(input, (), |_, state| state.add_wheel([x, y]));
}

/// Releases every key.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_input_release_keys(input: u64) {
    with_device(input, (), |map, state| state.release_keys(map));
}

/// Releases every mouse button.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_input_release_mouse_buttons(input: u64) {
    with_device(input, (), |map, state| state.release_mouse_buttons(map));
}

/// Releases every key and mouse button.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_input_release_all(input: u64) {
    with_device(input, (), |map, state| state.release_all(map));
}
