//! The animation world calls: a world is named by a nonzero integer, never a
//! pointer, and everything it holds stays in Rust.
//!
//! Every pointer argument is to memory the caller owns, read or written during
//! the call and never kept. Lists and texts come back through caller-sized
//! buffers: the return value is the full size, and the caller calls again with
//! a larger buffer when it is more than the capacity.

#![allow(
    unsafe_code,
    reason = "this module is where the caller's raw pointers become slices and references"
)]

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::slice;
use std::sync::{Mutex, PoisonError};

use voxel_animation::{
    Ease, Easing, Handle, Output, Player, Sample, Status, TrackKind, Transition, World,
};
use voxel_math::{Quat, Vec3};

use super::animation_types::{
    ClipShapeC, HandleC, KeyC, MarkerC, OutputsC, PlayOptionsC, PlayerStateC, SampleC,
    StatusChangeC, TrackC, TriggerC, clip_from_shape, string_at,
};
use super::buffer::Buffer;
use super::registry::Registry;

/// Every world.
static WORLDS: Registry<Mutex<World>> = Registry::new();

/// Runs `action` on the world a token names; `fallback` when there is none or
/// the action panics.
fn with_world<R>(token: u64, fallback: R, action: impl FnOnce(&mut World) -> R) -> R {
    let Some(entry) = WORLDS.get(token) else {
        return fallback;
    };
    let mut world = entry.lock().unwrap_or_else(PoisonError::into_inner);
    catch_unwind(AssertUnwindSafe(|| action(&mut world))).unwrap_or(fallback)
}

/// Runs `action` on a player; the default value when the world or the player
/// does not exist, or the action panics.
fn with_player<R: Default>(
    token: u64,
    player: HandleC,
    action: impl FnOnce(&mut Player) -> R,
) -> R {
    with_world(token, R::default(), |world| {
        world
            .player_mut(Handle::from(player))
            .map(action)
            .unwrap_or_default()
    })
}

/// The values a pointer and length describe; empty for a null or zero-length
/// input.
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

/// The string a pointer and length describe.
///
/// # Safety
///
/// Same as [`items`].
unsafe fn name_of(pointer: *const u8, length: usize) -> String {
    // SAFETY: guaranteed by the caller.
    String::from_utf8_lossy(unsafe { items(pointer, length) }).into_owned()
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

/// The easing a pair of codes names.
fn easing_of(transition: u32, ease: u32) -> Easing {
    Easing {
        transition: Transition::from_code(transition),
        ease: Ease::from_code(ease),
    }
}

/// Reads a sample from its C layout; its target is a span of `text`.
fn sample_from_c(value: &SampleC, text: &[u8]) -> Sample {
    Sample {
        target: string_at(text, value.target_offset, value.target_length),
        kind: TrackKind::from_code(value.kind),
        vector: Vec3::from_array(value.vector),
        rotation: Quat::from_array(value.rotation),
        flag: value.flag != 0,
    }
}

/// Creates a world and returns its token; zero on failure.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_animation_world_create() -> u64 {
    catch_unwind(|| WORLDS.insert(Mutex::new(World::new()))).unwrap_or(0)
}

/// Destroys a world.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_animation_world_destroy(world: u64) {
    WORLDS.remove(world);
}

/// Registers a clip and returns its handle.
///
/// # Safety
///
/// `shape` must point to a valid `ClipShapeC` whose arrays and text are valid
/// for the counts it states.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_animation_world_add_clip(
    world: u64,
    shape: *const ClipShapeC,
) -> HandleC {
    // SAFETY: the caller guarantees `shape` is valid for reads.
    let Some(shape) = (unsafe { shape.as_ref() }) else {
        return HandleC::from(Handle::default());
    };
    // SAFETY: the caller guarantees every array holds its stated count.
    let clip = unsafe {
        clip_from_shape(
            items::<TrackC>(shape.tracks, shape.track_count),
            items::<KeyC>(shape.keys, shape.key_count),
            items::<MarkerC>(shape.markers, shape.marker_count),
            items(shape.text, shape.text_length),
            shape.duration,
            shape.loop_mode,
        )
    };
    with_world(world, HandleC::from(Handle::default()), |world| {
        HandleC::from(world.add_clip(clip))
    })
}

/// Reports whether a clip handle is live.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_animation_world_has_clip(world: u64, clip: HandleC) -> u32 {
    with_world(world, 0, |world| {
        u32::from(world.has_clip(Handle::from(clip)))
    })
}

/// Destroys a clip.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_animation_world_destroy_clip(world: u64, clip: HandleC) {
    with_world(world, (), |world| world.destroy_clip(Handle::from(clip)));
}

/// Creates a player and returns its handle.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_animation_world_create_player(world: u64) -> HandleC {
    with_world(world, HandleC::from(Handle::default()), |world| {
        HandleC::from(world.create_player())
    })
}

/// Reports whether a player handle is live.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_animation_world_has_player(world: u64, player: HandleC) -> u32 {
    with_world(world, 0, |world| {
        u32::from(world.has_player(Handle::from(player)))
    })
}

/// Destroys a player.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_animation_world_destroy_player(world: u64, player: HandleC) {
    with_world(world, (), |world| {
        world.destroy_player(Handle::from(player))
    });
}

/// Lists handles: 0 clips, 1 players, anything else the players that finished
/// in the latest advance. Returns the full count.
///
/// # Safety
///
/// `output` must be valid for writes of `capacity` handles.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_animation_world_list(
    world: u64,
    kind: u32,
    output: *mut HandleC,
    capacity: usize,
) -> usize {
    with_world(world, 0, |world| {
        let handles = match kind {
            0 => world.clips(),
            1 => world.players(),
            _ => world.finished(),
        };
        let list: Vec<HandleC> = handles.iter().copied().map(HandleC::from).collect();
        // SAFETY: the caller guarantees `output` holds `capacity` handles.
        unsafe { write_items(&list, output, capacity) }
    })
}

/// Advances one player.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_animation_world_advance(world: u64, player: HandleC, delta_seconds: f32) {
    with_world(world, (), |world| {
        world.advance(Handle::from(player), delta_seconds);
    });
}

/// Advances every player.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_animation_world_advance_all(world: u64, delta_seconds: f32) {
    with_world(world, (), |world| world.advance_all(delta_seconds));
}

/// Supplies the pose a pending capture waits for.
///
/// # Safety
///
/// `samples` must hold `count` samples and `text` must hold `text_length`
/// bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_animation_world_apply_capture(
    world: u64,
    player: HandleC,
    samples: *const SampleC,
    count: usize,
    text: *const u8,
    text_length: usize,
) {
    // SAFETY: the caller guarantees both arrays hold their stated counts.
    let (samples, text) = unsafe { (items(samples, count), items(text, text_length)) };
    let pose = samples
        .iter()
        .map(|sample| sample_from_c(sample, text))
        .collect();
    with_world(world, (), |world| {
        world.apply_capture(Handle::from(player), pose);
    });
}

/// The bytes the strings of an output take.
fn output_text_length(output: &Output) -> usize {
    let samples: usize = output
        .samples
        .iter()
        .map(|sample| sample.target.len())
        .sum();
    let triggers: usize = output
        .triggers
        .iter()
        .map(|trigger| trigger.clip.len() + trigger.target.len() + trigger.event.len())
        .sum();
    let status: usize = output.status.iter().map(|change| change.clip.len()).sum();
    samples + triggers + status
}

/// Counts of an output as the integers the state carries.
fn count_of(length: usize) -> u32 {
    u32::try_from(length).unwrap_or(u32::MAX)
}

/// Packs the state a player exposes by value.
fn state_of(player: &Player, output: Option<&Output>) -> PlayerStateC {
    let section = player.section();
    let root = player.root_motion();
    let total = player.root_motion_accumulator();
    let capture = player.auto_capture_easing();
    let flags = u32::from(player.enabled())
        | (u32::from(player.playing()) << 1)
        | (u32::from(player.finished()) << 2)
        | (u32::from(player.capture_pending()) << 3)
        | (u32::from(player.auto_capture()) << 4)
        | (u32::from(player.has_section()) << 5)
        | (u32::from(section.active) << 6);
    PlayerStateC {
        flags,
        speed_scale: player.speed_scale(),
        playing_speed: player.playing_speed(),
        default_blend_seconds: player.default_blend_seconds(),
        auto_capture_duration: player.auto_capture_duration(),
        auto_capture_transition: capture.transition.code(),
        auto_capture_ease: capture.ease.code(),
        position: player.position(),
        length: player.length(),
        current_clip: HandleC::from(player.current_clip_handle()),
        section_from: section.from,
        section_to: section.to,
        root_motion_position: root.position.to_array(),
        root_motion_rotation: root.rotation.to_array(),
        root_total_position: total.position.to_array(),
        root_total_rotation: total.rotation.to_array(),
        text_revision: player.text_revision(),
        sample_count: output.map_or(0, |found| count_of(found.samples.len())),
        trigger_count: output.map_or(0, |found| count_of(found.triggers.len())),
        status_count: output.map_or(0, |found| count_of(found.status.len())),
        output_text_length: output.map_or(0, |found| count_of(output_text_length(found))),
    }
}

/// Writes what a player exposes by value; returns zero when there is no such
/// player.
///
/// # Safety
///
/// `state` must be valid for a write of a `PlayerStateC`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_animation_player_state(
    world: u64,
    player: HandleC,
    state: *mut PlayerStateC,
) -> u32 {
    if state.is_null() {
        return 0;
    }
    with_world(world, 0, |world| {
        let handle = Handle::from(player);
        let Some(found) = world.player(handle) else {
            return 0;
        };
        let packed = state_of(found, world.output(handle));
        // SAFETY: the caller guarantees `state` is writable.
        unsafe { state.write(packed) };
        1
    })
}

/// Appends a length-prefixed string.
fn put_text(bytes: &mut Vec<u8>, text: &str) {
    bytes.extend_from_slice(&count_of(text.len()).to_le_bytes());
    bytes.extend_from_slice(text.as_bytes());
}

/// Appends a count.
fn put_count(bytes: &mut Vec<u8>, count: usize) {
    bytes.extend_from_slice(&count_of(count).to_le_bytes());
}

/// Lays out every string a player holds: the current, assigned, autoplay and
/// root motion names; the queue; the clip slots with their handles; and the
/// chained pairs. Each string is a little-endian `u32` length and its bytes;
/// each list starts with a little-endian `u32` count.
fn player_text(player: &Player) -> Vec<u8> {
    let mut bytes = Vec::new();
    put_text(&mut bytes, player.current_clip());
    put_text(&mut bytes, player.assigned_clip());
    put_text(&mut bytes, player.autoplay());
    put_text(&mut bytes, player.root_motion_target());
    put_count(&mut bytes, player.queued().len());
    for name in player.queued() {
        put_text(&mut bytes, name);
    }
    put_count(&mut bytes, player.clips().len());
    for entry in player.clips() {
        bytes.extend_from_slice(&entry.clip.index.to_le_bytes());
        bytes.extend_from_slice(&entry.clip.generation.to_le_bytes());
        put_text(&mut bytes, &entry.name);
    }
    let next: Vec<(&str, &str)> = player.next_entries().collect();
    put_count(&mut bytes, next.len());
    for (from, to) in next {
        put_text(&mut bytes, from);
        put_text(&mut bytes, to);
    }
    bytes
}

/// Writes every string a player holds into a caller buffer; its length is set
/// to the size needed.
///
/// # Safety
///
/// `buffer` must point to a valid `Buffer` whose data is writable for its
/// capacity.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_animation_player_text(
    world: u64,
    player: HandleC,
    buffer: *mut Buffer,
) {
    // SAFETY: the caller guarantees `buffer` is valid.
    let Some(buffer) = (unsafe { buffer.as_mut() }) else {
        return;
    };
    let bytes = with_player(world, player, |found| player_text(found));
    // SAFETY: the caller guarantees the buffer's data is writable for its capacity.
    unsafe { buffer.fill(&bytes) };
}

/// Where the strings of an output are written in the caller's text.
struct TextWriter {
    /// The caller's text.
    target: *mut u8,
    /// The bytes that fit.
    capacity: usize,
    /// The bytes written.
    length: usize,
}

impl TextWriter {
    /// Appends a string and returns its offset and length; a string that does
    /// not fit is empty.
    fn push(&mut self, text: &str) -> (u32, u32) {
        let start = self.length;
        let end = start + text.len();
        if end > self.capacity || self.target.is_null() {
            return (0, 0);
        }
        // SAFETY: `start + text.len()` is within the caller's capacity, which
        // the caller guarantees is writable.
        let out = unsafe { slice::from_raw_parts_mut(self.target.add(start), text.len()) };
        out.copy_from_slice(text.as_bytes());
        self.length = end;
        (count_of(start), count_of(text.len()))
    }
}

/// Fills the caller's arrays with the outputs of the latest advance; returns
/// zero when there is no such player.
///
/// # Safety
///
/// `outputs` must point to a valid `OutputsC` whose arrays are writable for
/// their capacities.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_animation_player_outputs(
    world: u64,
    player: HandleC,
    outputs: *const OutputsC,
) -> u32 {
    // SAFETY: the caller guarantees `outputs` is valid for reads.
    let Some(outputs) = (unsafe { outputs.as_ref() }) else {
        return 0;
    };
    with_world(world, 0, |world| {
        let Some(output) = world.output(Handle::from(player)) else {
            return 0;
        };
        let mut text = TextWriter {
            target: outputs.text,
            capacity: outputs.text_capacity,
            length: 0,
        };
        let samples: Vec<SampleC> = output
            .samples
            .iter()
            .map(|sample| {
                let (target_offset, target_length) = text.push(&sample.target);
                SampleC {
                    kind: sample.kind.code(),
                    flag: u32::from(sample.flag),
                    vector: sample.vector.to_array(),
                    rotation: sample.rotation.to_array(),
                    target_offset,
                    target_length,
                }
            })
            .collect();
        let triggers: Vec<TriggerC> = output
            .triggers
            .iter()
            .map(|trigger| {
                let (clip_offset, clip_length) = text.push(&trigger.clip);
                let (target_offset, target_length) = text.push(&trigger.target);
                let (event_offset, event_length) = text.push(&trigger.event);
                TriggerC {
                    time: trigger.time,
                    clip_offset,
                    clip_length,
                    target_offset,
                    target_length,
                    event_offset,
                    event_length,
                }
            })
            .collect();
        let status: Vec<StatusChangeC> = output
            .status
            .iter()
            .map(|change| {
                let (clip_offset, clip_length) = text.push(&change.clip);
                StatusChangeC {
                    status: u32::from(change.status == Status::Finished),
                    clip_offset,
                    clip_length,
                }
            })
            .collect();
        // SAFETY: the caller guarantees each array is writable for its capacity.
        unsafe {
            write_items(&samples, outputs.samples, outputs.sample_capacity);
            write_items(&triggers, outputs.triggers, outputs.trigger_capacity);
            write_items(&status, outputs.status, outputs.status_capacity);
        }
        1
    })
}

/// Adds a clip slot to a player.
///
/// # Safety
///
/// `name` must hold `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_animation_player_add_clip(
    world: u64,
    player: HandleC,
    name: *const u8,
    length: usize,
    clip: HandleC,
) {
    // SAFETY: the caller guarantees `name` holds `length` bytes.
    let name = unsafe { name_of(name, length) };
    with_player(world, player, |found| {
        found.add_clip(&name, Handle::from(clip));
    });
}

/// Removes a clip slot from a player.
///
/// # Safety
///
/// `name` must hold `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_animation_player_remove_clip(
    world: u64,
    player: HandleC,
    name: *const u8,
    length: usize,
) {
    // SAFETY: the caller guarantees `name` holds `length` bytes.
    let name = unsafe { name_of(name, length) };
    with_player(world, player, |found| found.remove_clip(&name));
}

/// Removes every clip slot of a player.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_animation_player_clear_clips(world: u64, player: HandleC) {
    with_player(world, player, Player::clear_clips);
}

/// Enables or disables a player.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_animation_player_set_enabled(world: u64, player: HandleC, enabled: u32) {
    with_player(world, player, |found| found.set_enabled(enabled != 0));
}

/// Sets the clip a player plays on start.
///
/// # Safety
///
/// `name` must hold `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_animation_player_set_autoplay(
    world: u64,
    player: HandleC,
    name: *const u8,
    length: usize,
) {
    // SAFETY: the caller guarantees `name` holds `length` bytes.
    let name = unsafe { name_of(name, length) };
    with_player(world, player, |found| found.set_autoplay(&name));
}

/// Sets the global speed multiplier of a player.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_animation_player_set_speed_scale(world: u64, player: HandleC, scale: f32) {
    with_player(world, player, |found| found.set_speed_scale(scale));
}

/// Sets the blend time of pairs without their own.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_animation_player_set_default_blend_seconds(
    world: u64,
    player: HandleC,
    seconds: f32,
) {
    with_player(world, player, |found| {
        found.set_default_blend_seconds(seconds)
    });
}

/// Sets the blend time of one clip pair.
///
/// # Safety
///
/// `from` and `to` must hold their stated lengths.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_animation_player_set_blend_seconds(
    world: u64,
    player: HandleC,
    from: *const u8,
    from_length: usize,
    to: *const u8,
    to_length: usize,
    seconds: f32,
) {
    // SAFETY: the caller guarantees both names hold their stated lengths.
    let (from, to) = unsafe { (name_of(from, from_length), name_of(to, to_length)) };
    with_player(world, player, |found| {
        found.set_blend_seconds(&from, &to, seconds)
    });
}

/// The blend time of a clip pair.
///
/// # Safety
///
/// `from` and `to` must hold their stated lengths.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_animation_player_blend_seconds(
    world: u64,
    player: HandleC,
    from: *const u8,
    from_length: usize,
    to: *const u8,
    to_length: usize,
) -> f32 {
    // SAFETY: the caller guarantees both names hold their stated lengths.
    let (from, to) = unsafe { (name_of(from, from_length), name_of(to, to_length)) };
    with_player(world, player, |found| found.blend_seconds(&from, &to))
}

/// Sets the clip that follows another when it finishes.
///
/// # Safety
///
/// `from` and `to` must hold their stated lengths.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_animation_player_set_next(
    world: u64,
    player: HandleC,
    from: *const u8,
    from_length: usize,
    to: *const u8,
    to_length: usize,
) {
    // SAFETY: the caller guarantees both names hold their stated lengths.
    let (from, to) = unsafe { (name_of(from, from_length), name_of(to, to_length)) };
    with_player(world, player, |found| found.set_next(&from, &to));
}

/// Starts playing a clip.
///
/// # Safety
///
/// `name` must hold `length` bytes and `options` must be valid for reads.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_animation_player_play(
    world: u64,
    player: HandleC,
    name: *const u8,
    length: usize,
    options: *const PlayOptionsC,
) {
    // SAFETY: the caller guarantees `name` and `options` are valid.
    let (name, options) = unsafe { (name_of(name, length), options.as_ref().copied()) };
    let Some(options) = options else {
        return;
    };
    with_player(world, player, |found| found.play(&name, options.into()));
}

/// Plays a clip after capturing the current pose.
///
/// # Safety
///
/// `name` must hold `length` bytes and `options` must be valid for reads.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_animation_player_play_with_capture(
    world: u64,
    player: HandleC,
    name: *const u8,
    length: usize,
    duration_seconds: f32,
    transition: u32,
    ease: u32,
    options: *const PlayOptionsC,
) {
    // SAFETY: the caller guarantees `name` and `options` are valid.
    let (name, options) = unsafe { (name_of(name, length), options.as_ref().copied()) };
    let Some(options) = options else {
        return;
    };
    with_player(world, player, |found| {
        found.play_with_capture(
            &name,
            duration_seconds,
            options.into(),
            easing_of(transition, ease),
        );
    });
}

/// Restricts playback to a section in seconds.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_animation_player_set_section(
    world: u64,
    player: HandleC,
    from: f32,
    to: f32,
) {
    with_player(world, player, |found| found.set_section(from, to));
}

/// Restricts playback to the section between two markers.
///
/// # Safety
///
/// `from` and `to` must hold their stated lengths.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_animation_player_set_section_with_markers(
    world: u64,
    player: HandleC,
    from: *const u8,
    from_length: usize,
    to: *const u8,
    to_length: usize,
) {
    // SAFETY: the caller guarantees both names hold their stated lengths.
    let (from, to) = unsafe { (name_of(from, from_length), name_of(to, to_length)) };
    with_player(world, player, |found| {
        found.set_section_with_markers(&from, &to)
    });
}

/// Removes the section restriction.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_animation_player_reset_section(world: u64, player: HandleC) {
    with_player(world, player, Player::reset_section);
}

/// Turns automatic pose capture on or off.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_animation_player_set_auto_capture(
    world: u64,
    player: HandleC,
    capture: u32,
) {
    with_player(world, player, |found| found.set_auto_capture(capture != 0));
}

/// Sets the duration of automatic capture blends.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_animation_player_set_auto_capture_duration(
    world: u64,
    player: HandleC,
    seconds: f32,
) {
    with_player(world, player, |found| {
        found.set_auto_capture_duration(seconds)
    });
}

/// Sets the easing of automatic capture blends.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_animation_player_set_auto_capture_easing(
    world: u64,
    player: HandleC,
    transition: u32,
    ease: u32,
) {
    with_player(world, player, |found| {
        found.set_auto_capture_easing(easing_of(transition, ease));
    });
}

/// Sets the target whose motion is extracted.
///
/// # Safety
///
/// `target` must hold `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_animation_player_set_root_motion_target(
    world: u64,
    player: HandleC,
    target: *const u8,
    length: usize,
) {
    // SAFETY: the caller guarantees `target` holds `length` bytes.
    let target = unsafe { name_of(target, length) };
    with_player(world, player, |found| found.set_root_motion_target(&target));
}

/// Clears the root motion and its total.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_animation_player_reset_root_motion(world: u64, player: HandleC) {
    with_player(world, player, Player::reset_root_motion);
}

/// Queues a clip to play after the current one finishes.
///
/// # Safety
///
/// `name` must hold `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_animation_player_queue(
    world: u64,
    player: HandleC,
    name: *const u8,
    length: usize,
) {
    // SAFETY: the caller guarantees `name` holds `length` bytes.
    let name = unsafe { name_of(name, length) };
    with_player(world, player, |found| found.queue(&name));
}

/// Empties the queue of a player.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_animation_player_clear_queue(world: u64, player: HandleC) {
    with_player(world, player, Player::clear_queue);
}

/// Pauses a player.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_animation_player_pause(world: u64, player: HandleC) {
    with_player(world, player, Player::pause);
}

/// Stops a player; the position is kept when `keep_state` is nonzero.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_animation_player_stop(world: u64, player: HandleC, keep_state: u32) {
    with_player(world, player, |found| found.stop(keep_state != 0));
}

/// Moves the playback position of a player.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_animation_player_seek(world: u64, player: HandleC, seconds: f32) {
    with_player(world, player, |found| found.seek(seconds));
}
