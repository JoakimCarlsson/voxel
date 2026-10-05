#pragma once

#include <cstddef>
#include <cstdint>

/**
 * The boundary to the Rust audio mathematics. Every call is a pure function of
 * its arguments: scalars, or pointers to caller-owned structs that Rust reads
 * or fills during the call and never keeps. Nothing is allocated for C++ to
 * free. The structs mirror those in
 * `engine/rust/voxel_native/src/ffi/audio.rs`.
 */
extern "C" {

/** Reverb and filtering of a zone. */
struct VoxelAudioEnvironment {
    float reverb_send;
    float reverb_decay_seconds;
    float reverb_damping;
    float high_frequency_damping;
    float ambient_gain;
};

/** A zone box with a soft edge; basis holds the columns x, y and z. */
struct VoxelAudioZone {
    std::uint32_t enabled;
    float basis[3][3];
    float origin[3];
    float half_extents[3];
    float transition_distance;
};

/**
 * @brief Linearly interpolates two environments.
 * @param from Environment at weight 0.
 * @param to Environment at weight 1.
 * @param weight Blend factor, clamped to [0, 1].
 * @param result Receives the blend.
 */
void voxel_audio_blend(const VoxelAudioEnvironment* from,
                       const VoxelAudioEnvironment* to, float weight,
                       VoxelAudioEnvironment* result);
/**
 * @brief How strongly a position is inside a zone.
 * @param zone The zone box.
 * @param position World position.
 * @return Weight in [0, 1].
 */
float voxel_audio_zone_weight(const VoxelAudioZone* zone,
                              const float (*position)[3]);
/**
 * @brief Converts decibels to a linear gain.
 * @param decibels Level in decibels.
 * @return The gain; 0 at or below -80 dB.
 */
float voxel_audio_decibels_to_gain(float decibels);
/**
 * @brief Converts a linear gain to decibels.
 * @param gain Linear gain.
 * @return The level, at least -80 dB.
 */
float voxel_audio_gain_to_decibels(float gain);
/**
 * @brief Converts a duration to a frame count.
 * @param seconds Duration.
 * @param sample_rate Frames per second.
 * @return The frame count; 0 for a non-positive duration or zero rate.
 */
std::int64_t voxel_audio_frames_from_seconds(double seconds,
                                             std::uint32_t sample_rate);
/**
 * @brief Converts a frame count to seconds.
 * @param frames Frame count.
 * @param sample_rate Frames per second.
 * @return The duration; 0 for a zero rate.
 */
double voxel_audio_seconds_from_frames(std::int64_t frames,
                                       std::uint32_t sample_rate);
/**
 * @brief Hashes a bus name, ignoring ASCII case.
 * @param name First byte of the name; may be null when length is zero.
 * @param length Size of the name.
 * @return A nonzero identifier.
 */
std::uint32_t voxel_audio_bus_id(const std::uint8_t* name, std::size_t length);

/** A generational handle; mirrors Handle<Tag>. */
struct VoxelAudioHandle {
    std::uint32_t index;
    std::uint32_t generation;
};

/** A pose: basis columns x, y and z, then the origin. */
struct VoxelAudioTransform {
    float basis[3][3];
    float origin[3];
};

/** The shape of a clip; format 0 unknown, 1 wav, 2 flac, 3 mp3 and policy 0
 * automatic, 1 decompressed, 2 stream. */
struct VoxelAudioClipInfo {
    std::uint32_t format;
    std::uint32_t sample_rate;
    std::uint32_t channels;
    std::uint32_t reserved;
    std::int64_t frames;
    std::uint32_t policy;
};

/** How a world is sized; backend 0 null, 1 offline, 2 device. */
struct VoxelAudioWorldConfig {
    std::uint32_t backend;
    std::uint32_t sample_rate;
    std::uint32_t voice_budget;
    std::uint32_t command_capacity;
    std::uint32_t stream_voices;
    std::uint32_t stream_buffer_frames;
    float ramp_seconds;
};

/** A distance model and cone. */
struct VoxelAudioShaping {
    std::uint32_t rolloff;
    float minimum_distance;
    float maximum_distance;
    float cone_inner_degrees;
    float cone_outer_degrees;
    float cone_outer_gain;
};

/** A source snapshot; flags: bit 0 enabled, 1 looping, 2 spatial, 3 doppler,
 * 4 occlusion, 5 velocity supplied, 6 has previous. */
struct VoxelAudioSourceInput {
    VoxelAudioHandle handle;
    VoxelAudioShaping shaping;
    VoxelAudioTransform transform;
    float previous_origin[3];
    float velocity[3];
    std::uint32_t bus;
    std::int32_t priority;
    float doppler_scale;
    float obstruction;
    float smoothed_obstruction;
    std::uint32_t flags;
};

/** What an update derived for a source. */
struct VoxelAudioSourceOutput {
    float velocity[3];
    float smoothed_obstruction;
};

/** A listener snapshot; flags: bit 0 enabled, 1 velocity supplied, 2 has
 * previous. */
struct VoxelAudioListenerInput {
    VoxelAudioHandle handle;
    VoxelAudioTransform transform;
    float previous_origin[3];
    float velocity[3];
    float gain;
    std::uint32_t flags;
};

/** What an update derived for a listener. */
struct VoxelAudioListenerOutput {
    float velocity[3];
};

/** A zone snapshot; flags: bit 0 enabled, 1 exclusive. */
struct VoxelAudioZoneInput {
    VoxelAudioHandle handle;
    VoxelAudioTransform transform;
    float half_extents[3];
    VoxelAudioEnvironment environment;
    float transition_distance;
    float transition_seconds;
    std::int32_t priority;
    std::uint32_t flags;
};

/** A bus snapshot. */
struct VoxelAudioBusInput {
    std::uint32_t id;
    float gain;
    float low_pass;
    float reverb_send;
    std::uint32_t muted;
};

/** Obstruction settings. */
struct VoxelAudioObstructionSettings {
    std::uint32_t enabled;
    std::uint32_t queries_per_frame;
    float maximum_distance;
    float attack_seconds;
    float release_seconds;
    float direct_gain;
    float low_pass;
};

/** An obstruction query. */
struct VoxelAudioQuery {
    VoxelAudioHandle source;
    float listener[3];
    float position[3];
};

/** World counters. */
struct VoxelAudioStats {
    std::uint64_t sources;
    std::uint64_t voices;
    std::uint64_t audible_voices;
    std::uint64_t virtual_voices;
    std::uint64_t stolen_voices;
    std::uint64_t dropped_commands;
    std::uint64_t obstruction_queries;
    std::uint64_t rendered_frames;
};

/** What a source hands a new playback; flags: bit 0 looping, 1 spatial,
 * 2 doppler. */
struct VoxelAudioSourcePlay {
    VoxelAudioHandle source;
    VoxelAudioHandle resource;
    VoxelAudioShaping shaping;
    VoxelAudioTransform transform;
    std::uint32_t bus;
    std::int32_t priority;
    float doppler_scale;
    float gain;
    float pitch;
    float reverb_send;
    std::uint32_t flags;
};

/** A fire-and-forget sound. */
struct VoxelAudioOneShot {
    VoxelAudioHandle resource;
    float position[3];
    float velocity[3];
    VoxelAudioShaping shaping;
    std::uint32_t bus;
    std::int32_t priority;
    float gain;
    float pitch;
    float reverb_send;
    std::uint32_t spatial;
};

/** A playback's status; state 0 invalid, 1 playing, 2 paused, 3 finished. */
struct VoxelAudioStatus {
    std::uint32_t state;
    std::uint32_t virtualized;
    std::int64_t position;
};

/** One bus overlay of a mix. */
struct VoxelAudioMixBus {
    std::uint32_t bus;
    float gain;
    float low_pass;
    float reverb_send;
};

/** A mix handed to Rust. */
struct VoxelAudioMix {
    const std::uint8_t* name;
    std::size_t name_length;
    float master_gain;
    const VoxelAudioMixBus* buses;
    std::size_t bus_count;
};

/** A mix read from Rust; the lengths are the full sizes. */
struct VoxelAudioMixOut {
    std::uint8_t* name;
    std::size_t name_capacity;
    std::size_t name_length;
    float master_gain;
    VoxelAudioMixBus* buses;
    std::size_t bus_capacity;
    std::size_t bus_count;
};

/** One entry of a selection resource. */
struct VoxelAudioEntry {
    float weight;
    float gain;
};

/** The selection properties of a resource; mode 0 sequential, 1 shuffle,
 * 2 random. */
struct VoxelAudioResourceShape {
    std::uint32_t mode;
    std::uint32_t avoid_recent;
    float gain_minimum;
    float gain_maximum;
    float pitch_minimum;
    float pitch_maximum;
    const VoxelAudioEntry* entries;
    std::size_t entry_count;
};

/** Everything an update reads of the caller's state. */
struct VoxelAudioUpdateInput {
    float delta;
    std::uint32_t buses_dirty;
    const VoxelAudioSourceInput* sources;
    std::size_t source_count;
    const VoxelAudioListenerInput* listeners;
    std::size_t listener_count;
    const VoxelAudioZoneInput* zones;
    std::size_t zone_count;
    const VoxelAudioBusInput* buses;
    std::size_t bus_count;
    VoxelAudioHandle active_listener;
    VoxelAudioEnvironment default_environment;
    VoxelAudioObstructionSettings obstruction;
};

/** A tone to synthesise. */
struct VoxelAudioTone {
    float frequency_hz;
    std::uint32_t channels;
    std::uint32_t sample_rate;
    double seconds;
};

/** The state of a selector with caller-owned history buffers. */
struct VoxelAudioSelector {
    std::uint64_t state;
    std::uint64_t cursor;
    std::uint64_t* recent;
    std::size_t recent_length;
    std::size_t recent_capacity;
    std::uint64_t* bag;
    std::size_t bag_length;
    std::size_t bag_capacity;
};

/** The entry a selector chose. */
struct VoxelAudioSelection {
    std::uint64_t entry;
    float gain;
    float pitch;
};

/** A caller-owned byte buffer Rust writes a message into. */
struct VoxelAudioBuffer {
    std::uint8_t* data;
    std::size_t capacity;
    std::size_t length;
};

/** A request to move a stream's read position. */
struct VoxelAudioStreamSeek {
    std::uint64_t token;
    std::int64_t frame;
};

/**
 * How Rust asks C++ to decode formats it does not decode itself. Every callback
 * must finish normally; none may throw.
 */
struct VoxelAudioStreamCallbacks {
    void* user;
    /** Opens the file at a path; returns a nonzero token, or zero. */
    std::uint64_t (*open)(void* user, const std::uint8_t* path,
                          std::size_t length, VoxelAudioClipInfo* info);
    /** Decodes up to frames frames into out; returns how many. */
    std::size_t (*read)(void* user, std::uint64_t stream, float* out,
                        std::size_t frames);
    /** Moves a stream's read position. */
    void (*seek)(void* user, const VoxelAudioStreamSeek* request);
    /** Closes a stream. */
    void (*close)(void* user, std::uint64_t stream);
};

/** @brief Creates a world; returns its nonzero token, or zero. */
std::uint64_t
voxel_audio_world_create(const VoxelAudioWorldConfig* config,
                         const VoxelAudioStreamCallbacks* callbacks,
                         VoxelAudioWorldConfig* normalized);
/** @brief Destroys a world. */
void voxel_audio_world_destroy(std::uint64_t world);
/** @brief Renders from the mixer alone; for the device thread. */
std::size_t voxel_audio_world_render_device(std::uint64_t world, float* output,
                                            std::size_t frames);
/** @brief Renders from the control thread; returns the frames rendered. */
std::size_t voxel_audio_world_render(std::uint64_t world, float* output,
                                     std::size_t frames);
/** @brief The frames the mixer has rendered. */
std::int64_t voxel_audio_world_clock(std::uint64_t world);
/** @brief Writes the counters. */
void voxel_audio_world_stats(std::uint64_t world, VoxelAudioStats* stats);
/** @brief Registers a decoded clip. */
VoxelAudioHandle voxel_audio_world_add_clip(std::uint64_t world,
                                            const VoxelAudioClipInfo* info,
                                            const float* samples,
                                            std::size_t count);
/** @brief Registers a streamed clip; returns zero, or one with message set. */
std::int32_t voxel_audio_world_add_streaming_clip(std::uint64_t world,
                                                  const std::uint8_t* path,
                                                  std::size_t length,
                                                  VoxelAudioHandle* handle,
                                                  VoxelAudioClipInfo* info,
                                                  VoxelAudioBuffer* message);
/** @brief Reports whether the clip streams. */
std::uint32_t voxel_audio_world_clip_streams(std::uint64_t world,
                                             VoxelAudioHandle clip);
/** @brief Reports whether the clip exists and was not destroyed. */
std::uint32_t voxel_audio_world_has_clip(std::uint64_t world,
                                         VoxelAudioHandle clip);
/** @brief Reports whether the handle still names a clip slot. */
std::uint32_t voxel_audio_world_clip_exists(std::uint64_t world,
                                            VoxelAudioHandle clip);
/** @brief Writes a clip's shape; returns zero when there is no such clip. */
std::uint32_t voxel_audio_world_clip_info(std::uint64_t world,
                                          VoxelAudioHandle clip,
                                          VoxelAudioClipInfo* info);
/** @brief Destroys a clip once nothing plays it. */
void voxel_audio_world_destroy_clip(std::uint64_t world, VoxelAudioHandle clip);
/** @brief Lists handles: 0 clips, 1 resources, 2 playbacks, 3 finished. */
std::size_t voxel_audio_world_list(std::uint64_t world, std::uint32_t kind,
                                   VoxelAudioHandle* output,
                                   std::size_t capacity);
/** @brief Registers a selection resource over clips. */
VoxelAudioHandle voxel_audio_world_add_resource(
    std::uint64_t world, const VoxelAudioResourceShape* shape,
    const VoxelAudioHandle* clips, std::size_t clip_count);
/** @brief Registers a resource that plays one clip. */
VoxelAudioHandle voxel_audio_world_add_clip_resource(std::uint64_t world,
                                                     VoxelAudioHandle clip);
/** @brief Reports whether the resource exists. */
std::uint32_t voxel_audio_world_has_resource(std::uint64_t world,
                                             VoxelAudioHandle resource);
/** @brief Destroys a resource. */
void voxel_audio_world_destroy_resource(std::uint64_t world,
                                        VoxelAudioHandle resource);
/** @brief The first clip of a resource. */
VoxelAudioHandle voxel_audio_world_resource_clip(std::uint64_t world,
                                                 VoxelAudioHandle resource);
/** @brief Starts a playback of a source's resource. */
VoxelAudioHandle
voxel_audio_world_play_source(std::uint64_t world,
                              const VoxelAudioSourcePlay* source,
                              std::int64_t start);
/** @brief Starts a fire-and-forget sound. */
VoxelAudioHandle voxel_audio_world_play_one_shot(std::uint64_t world,
                                                 const VoxelAudioOneShot* shot);
/** @brief Pauses a playback. */
void voxel_audio_world_pause(std::uint64_t world, VoxelAudioHandle playback);
/** @brief Resumes a playback. */
void voxel_audio_world_resume(std::uint64_t world, VoxelAudioHandle playback);
/** @brief Stops a playback. */
void voxel_audio_world_stop(std::uint64_t world, VoxelAudioHandle playback);
/** @brief Stops every playback of a source. */
void voxel_audio_world_stop_source(std::uint64_t world,
                                   VoxelAudioHandle source);
/** @brief Stops every playback. */
void voxel_audio_world_stop_all(std::uint64_t world);
/** @brief Writes a playback's status. */
void voxel_audio_world_status(std::uint64_t world, VoxelAudioHandle playback,
                              VoxelAudioStatus* status);
/** @brief Advances the world; outputs get one entry per source and listener. */
void voxel_audio_world_update(std::uint64_t world,
                              const VoxelAudioUpdateInput* input,
                              VoxelAudioSourceOutput* source_output,
                              VoxelAudioListenerOutput* listener_output);
/** @brief Lists the obstruction queries; returns the full count. */
std::size_t voxel_audio_world_queries(std::uint64_t world,
                                      VoxelAudioQuery* output,
                                      std::size_t capacity);
/** @brief Writes the environment now applied. */
void voxel_audio_world_environment(std::uint64_t world,
                                   VoxelAudioEnvironment* environment);
/** @brief Restores an environment and marks the buses for resending. */
void voxel_audio_world_reset_environment(
    std::uint64_t world, const VoxelAudioEnvironment* environment);
/** @brief Sets the master gain. */
void voxel_audio_world_set_master_gain(std::uint64_t world, float gain);
/** @brief The master gain. */
float voxel_audio_world_master_gain(std::uint64_t world);
/** @brief Suspends or resumes the world. */
void voxel_audio_world_set_suspended(std::uint64_t world,
                                     std::uint32_t suspended);
/** @brief Reports whether the world is suspended. */
std::uint32_t voxel_audio_world_suspended(std::uint64_t world);
/** @brief Blends toward a mix over seconds. */
void voxel_audio_world_set_mix(std::uint64_t world, const VoxelAudioMix* mix,
                               float seconds);
/** @brief Blends the current mix back to rest. */
void voxel_audio_world_clear_mix(std::uint64_t world, float seconds);
/** @brief Reads a mix: 0 the one applied now, 1 the one blended toward. */
void voxel_audio_world_mix(std::uint64_t world, std::uint32_t which,
                           VoxelAudioMixOut* output);
/** @brief Reports whether a blend is running. */
std::uint32_t voxel_audio_world_mixing(std::uint64_t world);
/** @brief Blends two mixes. */
void voxel_audio_mix_blend(const VoxelAudioMix* from, const VoxelAudioMix* to,
                           float weight, VoxelAudioMixOut* output);
/** @brief Reads the shape of a WAV file from its bytes; 0 ok. */
std::int32_t voxel_audio_wav_probe(const std::uint8_t* data, std::size_t length,
                                   VoxelAudioClipInfo* info,
                                   VoxelAudioBuffer* message);
/** @brief Decodes a WAV file; count is the number of samples. */
std::int32_t voxel_audio_wav_decode(const std::uint8_t* data,
                                    std::size_t length, float* samples,
                                    std::size_t capacity, std::size_t* count,
                                    VoxelAudioClipInfo* info,
                                    VoxelAudioBuffer* message);
/** @brief Reads the shape of a WAV file on disk; 0 ok. */
std::int32_t voxel_audio_wav_stream_info(const std::uint8_t* path,
                                         std::size_t length,
                                         VoxelAudioClipInfo* info,
                                         VoxelAudioBuffer* message);
/** @brief Synthesises a tone; count is the number of samples. */
void voxel_audio_tone(const VoxelAudioTone* tone, float* samples,
                      std::size_t capacity, std::size_t* count,
                      VoxelAudioClipInfo* info);
/** @brief The loading policy of a clip. */
std::uint32_t
voxel_audio_resolved_stream_policy(std::uint32_t requested,
                                   const VoxelAudioClipInfo* info);
/** @brief Chooses an entry of a resource, updating the selector. */
void voxel_audio_select(VoxelAudioSelector* selector,
                        const VoxelAudioResourceShape* shape,
                        VoxelAudioSelection* selection);

/** @brief Fills interleaved stereo float frames on the audio thread. */
using VoxelAudioDeviceRender = void (*)(void* user, float* output,
                                        std::uint32_t frames);
/**
 * @brief Opens and starts an output device; zero on failure with message set.
 * @param rate Receives the rate the device runs at.
 * @param device_name Receives the device name.
 */
std::uint64_t voxel_audio_device_open(const std::uint8_t* name,
                                      std::size_t name_length,
                                      std::uint32_t sample_rate,
                                      VoxelAudioDeviceRender render, void* user,
                                      std::uint32_t* rate,
                                      VoxelAudioBuffer* device_name,
                                      VoxelAudioBuffer* message);
/** @brief Stops and closes a device; no callback runs after it returns. */
void voxel_audio_device_close(std::uint64_t device);
/** @brief Decodes a whole file; a token for the samples, or zero. */
std::uint64_t voxel_audio_decode(const std::uint8_t* data, std::size_t length,
                                 std::uint32_t format, VoxelAudioClipInfo* info,
                                 VoxelAudioBuffer* message);
/** @brief Copies out and releases decoded samples; returns the count held. */
std::size_t voxel_audio_decoded_take(std::uint64_t clip, float* samples,
                                     std::size_t capacity);
/** @brief Opens a file for streaming decode; a token, or zero. */
std::uint64_t voxel_audio_decoder_open(const std::uint8_t* path,
                                       std::size_t length, std::uint32_t format,
                                       VoxelAudioClipInfo* info,
                                       VoxelAudioBuffer* message);
/** @brief Decodes into out, which holds samples floats; returns frames. */
std::size_t voxel_audio_decoder_read(std::uint64_t stream, float* out,
                                     std::size_t samples);
/** @brief Moves a stream's read position. */
void voxel_audio_decoder_seek(std::uint64_t stream, std::int64_t frame);
/** @brief Closes a streaming decoder. */
void voxel_audio_decoder_close(std::uint64_t stream);

} // extern "C"

static_assert(sizeof(VoxelAudioHandle) == 8);
static_assert(sizeof(VoxelAudioTransform) == 48);
static_assert(sizeof(VoxelAudioClipInfo) == 32);
static_assert(sizeof(VoxelAudioWorldConfig) == 28);
static_assert(sizeof(VoxelAudioShaping) == 24);
static_assert(sizeof(VoxelAudioSourceInput) == 128);
static_assert(sizeof(VoxelAudioSourceOutput) == 16);
static_assert(sizeof(VoxelAudioListenerInput) == 88);
static_assert(sizeof(VoxelAudioListenerOutput) == 12);
static_assert(sizeof(VoxelAudioEnvironment) == 20);
static_assert(sizeof(VoxelAudioZoneInput) == 104);
static_assert(sizeof(VoxelAudioBusInput) == 20);
static_assert(sizeof(VoxelAudioObstructionSettings) == 28);
static_assert(sizeof(VoxelAudioQuery) == 32);
static_assert(sizeof(VoxelAudioStats) == 64);
static_assert(sizeof(VoxelAudioSourcePlay) == 116);
static_assert(sizeof(VoxelAudioOneShot) == 80);
static_assert(sizeof(VoxelAudioStatus) == 16);
static_assert(sizeof(VoxelAudioMixBus) == 16);
static_assert(sizeof(VoxelAudioMix) == 40);
static_assert(sizeof(VoxelAudioMixOut) == 56);
static_assert(sizeof(VoxelAudioEntry) == 8);
static_assert(sizeof(VoxelAudioResourceShape) == 40);
static_assert(sizeof(VoxelAudioUpdateInput) == 128);
static_assert(sizeof(VoxelAudioTone) == 24);
static_assert(sizeof(VoxelAudioSelector) == 64);
static_assert(sizeof(VoxelAudioSelection) == 16);
static_assert(sizeof(VoxelAudioBuffer) == 24);
static_assert(sizeof(VoxelAudioStreamSeek) == 16);
static_assert(sizeof(VoxelAudioStreamCallbacks) == 40);
