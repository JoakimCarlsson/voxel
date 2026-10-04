//! The audio world calls: creating a world, and everything the C++ facade asks
//! of it. A world is named by a nonzero integer, never a pointer; the world
//! itself stays in Rust.
//!
//! Every pointer argument is to memory the caller owns, read or written during
//! the call and never kept. Lists come back through caller-sized buffers: the
//! return value is the full count, and the caller calls again with a larger
//! buffer when it is more than the capacity.

#![allow(
    unsafe_code,
    reason = "this module is where the caller's raw pointers become slices and references"
)]

use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::slice;
use std::sync::{Arc, Mutex, PoisonError, RwLock};

use voxel_audio::{
    Clip, ClipInfo, EntryShape, Error, Format, Handle, Mix, Range, ResourceShape, SelectionMode,
    SharedMixer, Stream, StreamOpener, UpdateInput, WavOpener, World, WorldConfig, cannot_stream,
    unsupported,
};

use super::audio_types::{
    BusInputC, ClipInfoC, EnvironmentC, HandleC, ListenerInputC, ListenerOutputC, MixBusC,
    ObstructionSettingsC, OneShotC, QueryC, SourceInputC, SourceOutputC, SourcePlayC, StatsC,
    StatusC, WorldConfigC, ZoneInputC,
};
use super::buffer::Buffer;

/// Mirrors `VoxelAudioStreamCallbacks`: how Rust asks C++ to decode formats
/// Rust does not decode itself. Each returns after finishing; none unwinds.
#[repr(C)]
pub struct StreamCallbacks {
    /// Passed back to every callback.
    user: *mut c_void,
    /// Opens the file at a path; returns a nonzero stream token, or zero.
    open: Option<unsafe extern "C" fn(*mut c_void, *const u8, usize, *mut ClipInfoC) -> u64>,
    /// Decodes up to `frames` frames; returns how many.
    read: Option<unsafe extern "C" fn(*mut c_void, u64, *mut f32, usize) -> usize>,
    /// Moves a stream's read position.
    seek: Option<unsafe extern "C" fn(*mut c_void, *const SeekC)>,
    /// Closes a stream.
    close: Option<unsafe extern "C" fn(*mut c_void, u64)>,
}

/// Mirrors `VoxelAudioStreamSeek`: a request to move a stream's read position.
#[repr(C)]
pub struct SeekC {
    /// The stream.
    token: u64,
    /// The frame to move to.
    frame: i64,
}

/// The callbacks with the user pointer held as an address, so they can be sent
/// between threads; the C++ side promises the user object outlives the world.
#[derive(Clone, Copy)]
struct Foreign {
    /// The user object's address.
    user: usize,
    /// Opens a stream.
    open: Option<unsafe extern "C" fn(*mut c_void, *const u8, usize, *mut ClipInfoC) -> u64>,
    /// Reads frames.
    read: Option<unsafe extern "C" fn(*mut c_void, u64, *mut f32, usize) -> usize>,
    /// Seeks.
    seek: Option<unsafe extern "C" fn(*mut c_void, *const SeekC)>,
    /// Closes.
    close: Option<unsafe extern "C" fn(*mut c_void, u64)>,
}

/// A stream decoded by the C++ side.
struct ForeignStream {
    /// The callbacks.
    foreign: Foreign,
    /// The token the C++ side gave the stream.
    token: u64,
    /// The shape of the stream.
    info: ClipInfo,
}

impl Stream for ForeignStream {
    /// The shape of the stream.
    fn info(&self) -> &ClipInfo {
        &self.info
    }

    /// Asks the C++ side to decode frames.
    fn read(&mut self, interleaved: &mut [f32]) -> usize {
        let frames = interleaved.len() / self.info.channels.max(1) as usize;
        let Some(read) = self.foreign.read else {
            return 0;
        };
        // SAFETY: `interleaved` is writable for `frames` whole frames, and the
        // callback is the C++ side's, which promises to write at most that.
        unsafe {
            read(
                self.foreign.user as *mut c_void,
                self.token,
                interleaved.as_mut_ptr(),
                frames,
            )
        }
    }

    /// Asks the C++ side to move the read position.
    fn seek(&mut self, frame: i64) {
        if let Some(seek) = self.foreign.seek {
            let request = SeekC {
                token: self.token,
                frame,
            };
            // SAFETY: the callback is the C++ side's and reads the request
            // only during the call.
            unsafe { seek(self.foreign.user as *mut c_void, &raw const request) };
        }
    }
}

impl Drop for ForeignStream {
    /// Tells the C++ side the stream is no longer needed.
    fn drop(&mut self) {
        if let Some(close) = self.foreign.close {
            // SAFETY: the callback is the C++ side's and takes plain values.
            unsafe { close(self.foreign.user as *mut c_void, self.token) };
        }
    }
}

/// Opens WAV files in Rust and every other format through the C++ callbacks.
struct Opener {
    /// The callbacks, when the build has a decoder.
    foreign: Option<Foreign>,
}

impl StreamOpener for Opener {
    /// Opens the file with the decoder of its format.
    fn open(&mut self, path: &Path) -> Result<Box<dyn Stream>, Error> {
        let format = Format::of(path);
        if format == Format::Wav {
            return WavOpener.open(path);
        }
        if format == Format::Unknown {
            return Err(unsupported(path));
        }
        let Some(foreign) = self.foreign else {
            return Err(cannot_stream(format));
        };
        let Some(open) = foreign.open else {
            return Err(cannot_stream(format));
        };
        let text = path.to_string_lossy();
        let mut info = ClipInfoC::from(ClipInfo::default());
        // SAFETY: the path bytes and `info` outlive the call, and the callback
        // is the C++ side's.
        let token = unsafe {
            open(
                foreign.user as *mut c_void,
                text.as_ptr(),
                text.len(),
                &raw mut info,
            )
        };
        if token == 0 {
            return Err(cannot_stream(format));
        }
        Ok(Box::new(ForeignStream {
            foreign,
            token,
            info: info.into(),
        }))
    }
}

/// A world and the mixer the device thread renders from, kept apart so that
/// rendering never waits for the control thread.
struct Entry {
    /// The world, for the control thread.
    control: Mutex<World>,
    /// The mixer, for the device thread.
    mixer: SharedMixer,
}

/// One slot of the registry.
struct Slot {
    /// The generation of the world in the slot.
    generation: u32,
    /// The world, while it lives.
    entry: Option<Arc<Entry>>,
}

/// Every world.
static REGISTRY: RwLock<Vec<Slot>> = RwLock::new(Vec::new());

/// The world a token names.
fn lookup(token: u64) -> Option<Arc<Entry>> {
    let index = usize::try_from((token & 0xFFFF_FFFF).checked_sub(1)?).ok()?;
    let generation = u32::try_from(token >> 32).ok()?;
    let registry = REGISTRY.read().unwrap_or_else(PoisonError::into_inner);
    let slot = registry.get(index)?;
    if slot.generation == generation {
        slot.entry.clone()
    } else {
        None
    }
}

/// Runs `action` on the world a token names; `fallback` when there is none or
/// the action panics.
fn with_world<R>(token: u64, fallback: R, action: impl FnOnce(&mut World) -> R) -> R {
    let Some(entry) = lookup(token) else {
        return fallback;
    };
    let mut world = entry.control.lock().unwrap_or_else(PoisonError::into_inner);
    catch_unwind(AssertUnwindSafe(|| action(&mut world))).unwrap_or(fallback)
}

/// The bytes a pointer and length describe; empty for a null or zero-length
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

/// The path a byte string names.
fn path_of(bytes: &[u8]) -> PathBuf {
    PathBuf::from(String::from_utf8_lossy(bytes).into_owned())
}

/// Creates a world and returns its token; zero on failure. `normalized`
/// receives the configuration with defaults applied.
///
/// # Safety
///
/// `config` and `normalized` must point to valid `WorldConfigC` values, and
/// `callbacks` must be null or point to a valid `StreamCallbacks` whose user
/// object outlives the world.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_audio_world_create(
    config: *const WorldConfigC,
    callbacks: *const StreamCallbacks,
    normalized: *mut WorldConfigC,
) -> u64 {
    // SAFETY: the caller guarantees the pointers are valid.
    let (config, callbacks) = unsafe { (*config, callbacks.as_ref()) };
    let foreign = callbacks.map(|callbacks| Foreign {
        user: callbacks.user as usize,
        open: callbacks.open,
        read: callbacks.read,
        seek: callbacks.seek,
        close: callbacks.close,
    });
    let Ok(world) =
        catch_unwind(|| World::new(WorldConfig::from(config), Box::new(Opener { foreign })))
    else {
        return 0;
    };
    // SAFETY: the caller guarantees `normalized` is writable.
    unsafe { normalized.write(WorldConfigC::from(world.config())) };
    let entry = Arc::new(Entry {
        mixer: world.mixer(),
        control: Mutex::new(world),
    });
    let mut registry = REGISTRY.write().unwrap_or_else(PoisonError::into_inner);
    let index = registry
        .iter()
        .position(|slot| slot.entry.is_none())
        .unwrap_or_else(|| {
            registry.push(Slot {
                generation: 0,
                entry: None,
            });
            registry.len() - 1
        });
    let Some(slot) = registry.get_mut(index) else {
        return 0;
    };
    slot.generation = slot.generation.wrapping_add(1).max(1);
    slot.entry = Some(entry);
    (u64::from(slot.generation) << 32) | (index as u64 + 1)
}

/// Destroys a world.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_audio_world_destroy(world: u64) {
    let Some(index) = usize::try_from(world & 0xFFFF_FFFF)
        .ok()
        .and_then(|value| value.checked_sub(1))
    else {
        return;
    };
    let mut registry = REGISTRY.write().unwrap_or_else(PoisonError::into_inner);
    if let Some(slot) = registry.get_mut(index)
        && slot.generation == u32::try_from(world >> 32).unwrap_or(0)
    {
        slot.entry = None;
    }
}

/// Renders from the mixer alone, for the device thread; returns the frames
/// rendered.
///
/// # Safety
///
/// `output` must be valid for writes of `frames` stereo frames.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_audio_world_render_device(
    world: u64,
    output: *mut f32,
    frames: usize,
) -> usize {
    let Some(entry) = lookup(world) else {
        return 0;
    };
    if output.is_null() {
        return 0;
    }
    // SAFETY: the caller guarantees `output` holds `frames` stereo frames.
    let target = unsafe { slice::from_raw_parts_mut(output, frames * voxel_audio::CHANNELS) };
    entry.mixer.render(target)
}

/// Renders from the control thread, keeping the world's counters current;
/// returns the frames rendered.
///
/// # Safety
///
/// `output` must be valid for writes of `frames` stereo frames.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_audio_world_render(
    world: u64,
    output: *mut f32,
    frames: usize,
) -> usize {
    if output.is_null() {
        return 0;
    }
    // SAFETY: the caller guarantees `output` holds `frames` stereo frames.
    let target = unsafe { slice::from_raw_parts_mut(output, frames * voxel_audio::CHANNELS) };
    with_world(world, 0, |world| world.render(target))
}

/// The frames the mixer has rendered.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_audio_world_clock(world: u64) -> i64 {
    lookup(world).map_or(0, |entry| entry.mixer.clock())
}

/// Writes the counters.
///
/// # Safety
///
/// `stats` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_audio_world_stats(world: u64, stats: *mut StatsC) {
    let value = with_world(world, Default::default(), |world| world.stats());
    // SAFETY: the caller guarantees `stats` is writable.
    unsafe { stats.write(value.into()) };
}

/// Registers a decoded clip.
///
/// # Safety
///
/// `info` must be valid and `samples` readable for `count` floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_audio_world_add_clip(
    world: u64,
    info: *const ClipInfoC,
    samples: *const f32,
    count: usize,
) -> HandleC {
    // SAFETY: the caller guarantees both pointers.
    let (info, samples) = unsafe { (*info, items(samples, count).to_vec()) };
    let clip = Clip::new(info.into(), samples);
    with_world(world, HandleC::from(Handle::default()), |world| {
        world.add_clip(clip).into()
    })
}

/// Registers a streamed clip; returns zero, or one with `message` set.
///
/// # Safety
///
/// `path` must be readable for `length` bytes, `handle` and `info` writable,
/// and `message` a valid buffer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_audio_world_add_streaming_clip(
    world: u64,
    path: *const u8,
    length: usize,
    handle: *mut HandleC,
    info: *mut ClipInfoC,
    message: *mut Buffer,
) -> i32 {
    // SAFETY: the caller guarantees the path.
    let path = path_of(unsafe { items(path, length) });
    let result = with_world(world, Err(Error::new("no such audio world")), |world| {
        let added = world.add_streaming_clip(&path)?;
        let shape = world.clip_info(added).unwrap_or_default();
        Ok((added, shape))
    });
    match result {
        Ok((added, shape)) => {
            // SAFETY: the caller guarantees both outputs are writable.
            unsafe {
                handle.write(added.into());
                info.write(shape.into());
            }
            0
        }
        Err(error) => {
            // SAFETY: the caller guarantees `message` is a valid buffer.
            unsafe { (*message).fill(error.message().as_bytes()) };
            1
        }
    }
}

/// Reports whether the clip streams.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_audio_world_clip_streams(world: u64, clip: HandleC) -> u32 {
    with_world(world, 0, |world| u32::from(world.clip_streams(clip.into())))
}

/// Reports whether the clip exists and was not destroyed.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_audio_world_has_clip(world: u64, clip: HandleC) -> u32 {
    with_world(world, 0, |world| u32::from(world.has_clip(clip.into())))
}

/// Reports whether the handle still names a slot.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_audio_world_clip_exists(world: u64, clip: HandleC) -> u32 {
    with_world(world, 0, |world| u32::from(world.clip_exists(clip.into())))
}

/// Writes a clip's shape; returns zero when there is no such clip.
///
/// # Safety
///
/// `info` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_audio_world_clip_info(
    world: u64,
    clip: HandleC,
    info: *mut ClipInfoC,
) -> u32 {
    match with_world(world, None, |world| world.clip_info(clip.into())) {
        Some(shape) => {
            // SAFETY: the caller guarantees `info` is writable.
            unsafe { info.write(shape.into()) };
            1
        }
        None => 0,
    }
}

/// Destroys a clip once nothing plays it.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_audio_world_destroy_clip(world: u64, clip: HandleC) {
    with_world(world, (), |world| world.destroy_clip(clip.into()));
}

/// Lists handles: 0 clips, 1 resources, 2 playbacks, 3 finished playbacks.
/// Returns the full count.
///
/// # Safety
///
/// `output` must be writable for `capacity` handles.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_audio_world_list(
    world: u64,
    kind: u32,
    output: *mut HandleC,
    capacity: usize,
) -> usize {
    let handles: Vec<HandleC> = with_world(world, Vec::new(), |world| {
        let listed = match kind {
            0 => world.clip_handles(),
            1 => world.resource_handles(),
            2 => world.playback_handles(),
            _ => world.finished_handles(),
        };
        listed.iter().copied().map(HandleC::from).collect()
    });
    // SAFETY: the caller guarantees `output` is writable for `capacity`.
    unsafe { write_items(&handles, output, capacity) }
}

/// One entry of a resource.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct EntryC {
    /// Relative chance.
    weight: f32,
    /// Entry gain.
    gain: f32,
}

/// The selection properties of a resource.
#[repr(C)]
pub struct ResourceShapeC {
    /// 0 sequential, 1 shuffle, 2 random.
    mode: u32,
    /// How many recent entries are skipped.
    avoid_recent: u32,
    /// Gain range minimum.
    gain_minimum: f32,
    /// Gain range maximum.
    gain_maximum: f32,
    /// Pitch range minimum.
    pitch_minimum: f32,
    /// Pitch range maximum.
    pitch_maximum: f32,
    /// The entries.
    entries: *const EntryC,
    /// How many entries.
    entry_count: usize,
}

impl ResourceShapeC {
    /// Reads the shape.
    ///
    /// # Safety
    ///
    /// `entries` must be readable for `entry_count` entries.
    pub(super) unsafe fn read(&self) -> ResourceShape {
        // SAFETY: guaranteed by the caller.
        let entries = unsafe { items(self.entries, self.entry_count) };
        ResourceShape {
            mode: match self.mode {
                0 => SelectionMode::Sequential,
                1 => SelectionMode::Shuffle,
                _ => SelectionMode::Random,
            },
            avoid_recent: self.avoid_recent,
            gain: Range {
                minimum: self.gain_minimum,
                maximum: self.gain_maximum,
            },
            pitch: Range {
                minimum: self.pitch_minimum,
                maximum: self.pitch_maximum,
            },
            entries: entries
                .iter()
                .map(|entry| EntryShape {
                    weight: entry.weight,
                    gain: entry.gain,
                })
                .collect(),
        }
    }
}

/// Registers a selection resource over clips.
///
/// # Safety
///
/// `shape` must be valid with readable entries, and `clips` readable for
/// `clip_count` handles.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_audio_world_add_resource(
    world: u64,
    shape: *const ResourceShapeC,
    clips: *const HandleC,
    clip_count: usize,
) -> HandleC {
    // SAFETY: the caller guarantees the pointers.
    let (shape, clips) = unsafe {
        (
            (*shape).read(),
            items(clips, clip_count)
                .iter()
                .copied()
                .map(Handle::from)
                .collect::<Vec<_>>(),
        )
    };
    with_world(world, HandleC::from(Handle::default()), |world| {
        world.add_resource(shape, &clips).into()
    })
}

/// Registers a resource that plays one clip.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_audio_world_add_clip_resource(world: u64, clip: HandleC) -> HandleC {
    with_world(world, HandleC::from(Handle::default()), |world| {
        world.add_clip_resource(clip.into()).into()
    })
}

/// Reports whether the resource exists.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_audio_world_has_resource(world: u64, resource: HandleC) -> u32 {
    with_world(world, 0, |world| {
        u32::from(world.has_resource(resource.into()))
    })
}

/// Destroys a resource.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_audio_world_destroy_resource(world: u64, resource: HandleC) {
    with_world(world, (), |world| world.destroy_resource(resource.into()));
}

/// The first clip of a resource.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_audio_world_resource_clip(world: u64, resource: HandleC) -> HandleC {
    with_world(world, HandleC::from(Handle::default()), |world| {
        world.resource_clip(resource.into()).into()
    })
}

/// Starts a playback of a source's resource.
///
/// # Safety
///
/// `source` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_audio_world_play_source(
    world: u64,
    source: *const SourcePlayC,
    start: i64,
) -> HandleC {
    // SAFETY: the caller guarantees `source` is valid.
    let play = unsafe { (&*source).into() };
    with_world(world, HandleC::from(Handle::default()), |world| {
        world.play_source(&play, start).into()
    })
}

/// Starts a fire-and-forget sound.
///
/// # Safety
///
/// `shot` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_audio_world_play_one_shot(
    world: u64,
    shot: *const OneShotC,
) -> HandleC {
    // SAFETY: the caller guarantees `shot` is valid.
    let shot = unsafe { (&*shot).into() };
    with_world(world, HandleC::from(Handle::default()), |world| {
        world.play_one_shot(&shot).into()
    })
}

/// Pauses a playback.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_audio_world_pause(world: u64, playback: HandleC) {
    with_world(world, (), |world| world.pause(playback.into()));
}

/// Resumes a playback.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_audio_world_resume(world: u64, playback: HandleC) {
    with_world(world, (), |world| world.resume(playback.into()));
}

/// Stops a playback.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_audio_world_stop(world: u64, playback: HandleC) {
    with_world(world, (), |world| world.stop(playback.into()));
}

/// Stops every playback of a source.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_audio_world_stop_source(world: u64, source: HandleC) {
    with_world(world, (), |world| world.stop_source(source.into()));
}

/// Stops every playback.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_audio_world_stop_all(world: u64) {
    with_world(world, (), |world| world.stop_all());
}

/// Writes a playback's status.
///
/// # Safety
///
/// `status` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_audio_world_status(
    world: u64,
    playback: HandleC,
    status: *mut StatusC,
) {
    let value = with_world(
        world,
        voxel_audio::PlaybackStatus {
            state: voxel_audio::PlaybackState::Invalid,
            virtualized: false,
            position: 0,
        },
        |world| world.status(playback.into()),
    );
    // SAFETY: the caller guarantees `status` is writable.
    unsafe { status.write(value.into()) };
}

/// Everything an update reads of the caller's state.
#[repr(C)]
pub struct UpdateInputC {
    /// Seconds since the last update.
    delta: f32,
    /// Nonzero when a bus changed.
    buses_dirty: u32,
    /// The sources.
    sources: *const SourceInputC,
    /// How many sources.
    source_count: usize,
    /// The listeners.
    listeners: *const ListenerInputC,
    /// How many listeners.
    listener_count: usize,
    /// The zones.
    zones: *const ZoneInputC,
    /// How many zones.
    zone_count: usize,
    /// The buses.
    buses: *const BusInputC,
    /// How many buses.
    bus_count: usize,
    /// The listener that hears.
    active_listener: HandleC,
    /// The environment outside every zone.
    default_environment: EnvironmentC,
    /// The obstruction settings.
    obstruction: ObstructionSettingsC,
}

/// Advances the world. `source_output` and `listener_output` receive one entry
/// per source and listener.
///
/// # Safety
///
/// `input` must be valid with readable arrays, and the outputs writable for
/// the counts it names.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_audio_world_update(
    world: u64,
    input: *const UpdateInputC,
    source_output: *mut SourceOutputC,
    listener_output: *mut ListenerOutputC,
) {
    // SAFETY: the caller guarantees `input` and its arrays.
    let (input, sources, listeners, zones, buses) = unsafe {
        let input = &*input;
        (
            input,
            items(input.sources, input.source_count)
                .iter()
                .map(Into::into)
                .collect::<Vec<_>>(),
            items(input.listeners, input.listener_count)
                .iter()
                .map(Into::into)
                .collect::<Vec<_>>(),
            items(input.zones, input.zone_count)
                .iter()
                .map(Into::into)
                .collect::<Vec<_>>(),
            items(input.buses, input.bus_count)
                .iter()
                .map(Into::into)
                .collect::<Vec<_>>(),
        )
    };
    let snapshot = UpdateInput {
        delta: input.delta,
        sources: &sources,
        listeners: &listeners,
        active_listener: input.active_listener.into(),
        zones: &zones,
        buses: &buses,
        default_environment: (&input.default_environment).into(),
        obstruction: (&input.obstruction).into(),
        buses_dirty: input.buses_dirty != 0,
    };
    let output = with_world(world, None, |world| Some(world.update(&snapshot)));
    let Some(output) = output else {
        return;
    };
    let derived: Vec<SourceOutputC> = output
        .sources
        .iter()
        .map(|source| SourceOutputC {
            velocity: source.velocity.to_array(),
            smoothed_obstruction: source.smoothed_obstruction,
        })
        .collect();
    let heard: Vec<ListenerOutputC> = output
        .listeners
        .iter()
        .map(|listener| ListenerOutputC {
            velocity: listener.velocity.to_array(),
        })
        .collect();
    // SAFETY: the caller guarantees the outputs are writable for the counts.
    unsafe {
        write_items(&derived, source_output, input.source_count);
        write_items(&heard, listener_output, input.listener_count);
    }
}

/// Lists the obstruction queries scheduled at the last update. Returns the
/// full count.
///
/// # Safety
///
/// `output` must be writable for `capacity` queries.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_audio_world_queries(
    world: u64,
    output: *mut QueryC,
    capacity: usize,
) -> usize {
    let queries: Vec<QueryC> = with_world(world, Vec::new(), |world| {
        world.obstruction_queries().iter().map(Into::into).collect()
    });
    // SAFETY: the caller guarantees `output` is writable for `capacity`.
    unsafe { write_items(&queries, output, capacity) }
}

/// Writes the environment now applied.
///
/// # Safety
///
/// `environment` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_audio_world_environment(world: u64, environment: *mut EnvironmentC) {
    let value = with_world(world, Default::default(), |world| *world.environment());
    // SAFETY: the caller guarantees `environment` is writable.
    unsafe { environment.write(value.into()) };
}

/// Restores an environment and marks the buses for resending.
///
/// # Safety
///
/// `environment` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_audio_world_reset_environment(
    world: u64,
    environment: *const EnvironmentC,
) {
    // SAFETY: the caller guarantees `environment` is valid.
    let value = unsafe { (&*environment).into() };
    with_world(world, (), |world| world.reset_environment(value));
}

/// Sets the master gain.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_audio_world_set_master_gain(world: u64, gain: f32) {
    with_world(world, (), |world| world.set_master_gain(gain));
}

/// The master gain.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_audio_world_master_gain(world: u64) -> f32 {
    with_world(world, 1.0, |world| world.master_gain())
}

/// Suspends or resumes the world.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_audio_world_set_suspended(world: u64, suspended: u32) {
    with_world(world, (), |world| world.set_suspended(suspended != 0));
}

/// Reports whether the world is suspended.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_audio_world_suspended(world: u64) -> u32 {
    with_world(world, 0, |world| u32::from(world.suspended()))
}

/// A mix handed in.
#[repr(C)]
pub struct MixC {
    /// The name.
    name: *const u8,
    /// The name's length.
    name_length: usize,
    /// The master gain.
    master_gain: f32,
    /// The overlays.
    buses: *const MixBusC,
    /// How many overlays.
    bus_count: usize,
}

impl MixC {
    /// Reads the mix.
    ///
    /// # Safety
    ///
    /// The name and overlays must be readable for their lengths.
    unsafe fn read(&self) -> Mix {
        // SAFETY: guaranteed by the caller.
        let (name, buses) = unsafe {
            (
                items(self.name, self.name_length).to_vec(),
                items(self.buses, self.bus_count),
            )
        };
        Mix {
            name,
            master_gain: self.master_gain,
            buses: buses.iter().map(Into::into).collect(),
        }
    }
}

/// A mix read out; the lengths are the full sizes.
#[repr(C)]
pub struct MixOutC {
    /// Receives the name.
    name: *mut u8,
    /// Capacity of `name`.
    name_capacity: usize,
    /// Set to the name's full length.
    name_length: usize,
    /// Set to the master gain.
    master_gain: f32,
    /// Receives the overlays.
    buses: *mut MixBusC,
    /// Capacity of `buses`.
    bus_capacity: usize,
    /// Set to the full overlay count.
    bus_count: usize,
}

impl MixOutC {
    /// Writes as much of the mix as fits and records its full size.
    ///
    /// # Safety
    ///
    /// The buffers must be writable for their capacities.
    unsafe fn write(&mut self, mix: &Mix) {
        let overlays: Vec<MixBusC> = mix.buses.iter().map(Into::into).collect();
        // SAFETY: guaranteed by the caller.
        unsafe {
            self.name_length = write_items(&mix.name, self.name, self.name_capacity);
            self.bus_count = write_items(&overlays, self.buses, self.bus_capacity);
        }
        self.master_gain = mix.master_gain;
    }
}

/// Blends toward a mix over `seconds`.
///
/// # Safety
///
/// `mix` must be valid with readable name and overlays.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_audio_world_set_mix(world: u64, mix: *const MixC, seconds: f32) {
    // SAFETY: the caller guarantees `mix` and its arrays.
    let mix = unsafe { (*mix).read() };
    with_world(world, (), |world| world.set_mix(mix, seconds));
}

/// Blends the current mix back to rest.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_audio_world_clear_mix(world: u64, seconds: f32) {
    with_world(world, (), |world| world.clear_mix(seconds));
}

/// Reads a mix: 0 the one applied now, 1 the one being blended toward.
///
/// # Safety
///
/// `output` must be valid with writable buffers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_audio_world_mix(world: u64, which: u32, output: *mut MixOutC) {
    let mix = with_world(world, Mix::default(), |world| {
        if which == 0 {
            world.mix().clone()
        } else {
            world.target_mix().clone()
        }
    });
    // SAFETY: the caller guarantees `output` and its buffers.
    unsafe { (*output).write(&mix) };
}

/// Reports whether a blend is running.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_audio_world_mixing(world: u64) -> u32 {
    with_world(world, 0, |world| u32::from(world.mixing()))
}

/// Blends two mixes.
///
/// # Safety
///
/// `from` and `to` must be valid with readable arrays, and `output` valid with
/// writable buffers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_audio_mix_blend(
    from: *const MixC,
    to: *const MixC,
    weight: f32,
    output: *mut MixOutC,
) {
    // SAFETY: the caller guarantees all three pointers and their arrays.
    let (from, to) = unsafe { ((*from).read(), (*to).read()) };
    let blended = voxel_audio::blend_mix(&from, &to, weight);
    // SAFETY: the caller guarantees `output` and its buffers.
    unsafe { (*output).write(&blended) };
}

/// The sizes of the C structs, asserted against `sizeof` in
/// `engine/audio/audio_bridge.hpp`.
const _: () = {
    assert!(size_of::<MixC>() == 40);
    assert!(size_of::<MixOutC>() == 56);
    assert!(size_of::<EntryC>() == 8);
    assert!(size_of::<ResourceShapeC>() == 40);
    assert!(size_of::<UpdateInputC>() == 128);
    assert!(size_of::<StreamCallbacks>() == 40);
    assert!(size_of::<SeekC>() == 16);
};
