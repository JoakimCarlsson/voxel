#pragma once

#include <cstddef>
#include <cstdint>
#include <voxel/animation_clip.hpp>

/**
 * The boundary to the Rust animation. A world is named by a nonzero token and
 * lives in Rust; every pointer argument is to memory C++ owns, read or written
 * during the call and never kept. Strings travel as spans of a caller-owned
 * byte text. The structs mirror those in
 * `engine/rust/voxel_native/src/ffi/animation_types.rs`.
 */
extern "C" {

/** A generational handle; mirrors Handle<Tag>. */
struct VoxelAnimationHandle {
    std::uint32_t index;
    std::uint32_t generation;
};

/** A keyframe; its event name is a span of the clip text. */
struct VoxelAnimationKey {
    float time;
    float vector[3];
    float rotation[4];
    std::uint32_t flag;
    std::uint32_t transition;
    std::uint32_t ease;
    std::uint32_t event_offset;
    std::uint32_t event_length;
};

/** A track; the next key_count keys of the clip belong to it. */
struct VoxelAnimationTrack {
    std::uint32_t kind;
    std::uint32_t interpolation;
    std::uint32_t enabled;
    std::uint32_t key_count;
    std::uint32_t target_offset;
    std::uint32_t target_length;
};

/** A named time of a clip. */
struct VoxelAnimationMarker {
    float time;
    std::uint32_t name_offset;
    std::uint32_t name_length;
};

/** A clip: loop_mode 0 none, 1 linear, 2 pingpong. */
struct VoxelAnimationClipShape {
    float duration;
    std::uint32_t loop_mode;
    const VoxelAnimationTrack* tracks;
    std::size_t track_count;
    const VoxelAnimationKey* keys;
    std::size_t key_count;
    const VoxelAnimationMarker* markers;
    std::size_t marker_count;
    const std::uint8_t* text;
    std::size_t text_length;
};

/** A pose sample; kind 0 position, 1 rotation, 2 scale, 3 active, 4 event. */
struct VoxelAnimationSample {
    std::uint32_t kind;
    std::uint32_t flag;
    float vector[3];
    float rotation[4];
    std::uint32_t target_offset;
    std::uint32_t target_length;
};

/** An event key that playback passed over. */
struct VoxelAnimationTrigger {
    float time;
    std::uint32_t clip_offset;
    std::uint32_t clip_length;
    std::uint32_t target_offset;
    std::uint32_t target_length;
    std::uint32_t event_offset;
    std::uint32_t event_length;
};

/** A clip that started (status 0) or finished (status 1). */
struct VoxelAnimationStatusChange {
    std::uint32_t status;
    std::uint32_t clip_offset;
    std::uint32_t clip_length;
};

/** Options for starting playback; a negative blend means the configured one. */
struct VoxelAnimationPlayOptions {
    float blend_seconds;
    float speed;
    std::uint32_t from_end;
};

/** A span of playback time, possibly wrapping across a loop. */
struct VoxelAnimationRange {
    float from;
    float to;
    float low;
    float high;
    std::uint32_t wrapped;
};

/** Everything a player exposes by value; flags: bit 0 enabled, 1 playing,
 * 2 finished, 3 capture pending, 4 auto capture, 5 section wanted, 6 section
 * active. */
struct VoxelAnimationPlayerState {
    std::uint32_t flags;
    float speed_scale;
    float playing_speed;
    float default_blend_seconds;
    float auto_capture_duration;
    std::uint32_t auto_capture_transition;
    std::uint32_t auto_capture_ease;
    float position;
    float length;
    VoxelAnimationHandle current_clip;
    float section_from;
    float section_to;
    float root_motion_position[3];
    float root_motion_rotation[4];
    float root_total_position[3];
    float root_total_rotation[4];
    std::uint32_t text_revision;
    std::uint32_t sample_count;
    std::uint32_t trigger_count;
    std::uint32_t status_count;
    std::uint32_t output_text_length;
};

/** Caller-owned arrays for the outputs of an advance. */
struct VoxelAnimationOutputs {
    VoxelAnimationSample* samples;
    std::size_t sample_capacity;
    VoxelAnimationTrigger* triggers;
    std::size_t trigger_capacity;
    VoxelAnimationStatusChange* status;
    std::size_t status_capacity;
    std::uint8_t* text;
    std::size_t text_capacity;
};

/** A caller-owned byte buffer Rust writes a message into. */
struct VoxelAnimationBuffer {
    std::uint8_t* data;
    std::size_t capacity;
    std::size_t length;
};

/** @brief Evaluates an easing curve. */
float voxel_animation_ease_curve(float blend, std::uint32_t transition,
                                 std::uint32_t ease);
/** @brief Samples a position or scale track. */
void voxel_animation_sample_vector(const VoxelAnimationKey* keys,
                                   std::size_t count,
                                   std::uint32_t interpolation, float time,
                                   const float (*fallback)[3],
                                   float (*result)[3]);
/** @brief Samples a rotation track. */
void voxel_animation_sample_rotation(const VoxelAnimationKey* keys,
                                     std::size_t count,
                                     std::uint32_t interpolation, float time,
                                     const float (*fallback)[4],
                                     float (*result)[4]);
/** @brief Samples an active track; returns the flag. */
std::uint32_t voxel_animation_sample_flag(const VoxelAnimationKey* keys,
                                          std::size_t count, float time,
                                          std::uint32_t fallback);
/** @brief Lists the keys a range passed over; returns the full count. */
std::size_t voxel_animation_keys_in_range(const VoxelAnimationKey* keys,
                                          std::size_t count,
                                          const VoxelAnimationRange* range,
                                          std::uint64_t* output,
                                          std::size_t capacity);

/** @brief Creates a world; returns its nonzero token, or zero. */
std::uint64_t voxel_animation_world_create();
/** @brief Destroys a world. */
void voxel_animation_world_destroy(std::uint64_t world);
/** @brief Registers a clip. */
VoxelAnimationHandle
voxel_animation_world_add_clip(std::uint64_t world,
                               const VoxelAnimationClipShape* shape);
/** @brief Reports whether a clip handle is live. */
std::uint32_t voxel_animation_world_has_clip(std::uint64_t world,
                                             VoxelAnimationHandle clip);
/** @brief Destroys a clip. */
void voxel_animation_world_destroy_clip(std::uint64_t world,
                                        VoxelAnimationHandle clip);
/** @brief Creates a player. */
VoxelAnimationHandle voxel_animation_world_create_player(std::uint64_t world);
/** @brief Reports whether a player handle is live. */
std::uint32_t voxel_animation_world_has_player(std::uint64_t world,
                                               VoxelAnimationHandle player);
/** @brief Destroys a player. */
void voxel_animation_world_destroy_player(std::uint64_t world,
                                          VoxelAnimationHandle player);
/** @brief Lists handles: 0 clips, 1 players, 2 players that finished. */
std::size_t voxel_animation_world_list(std::uint64_t world, std::uint32_t kind,
                                       VoxelAnimationHandle* output,
                                       std::size_t capacity);
/** @brief Advances one player. */
void voxel_animation_world_advance(std::uint64_t world,
                                   VoxelAnimationHandle player,
                                   float delta_seconds);
/** @brief Advances every player. */
void voxel_animation_world_advance_all(std::uint64_t world,
                                       float delta_seconds);
/** @brief Supplies the pose a pending capture waits for. */
void voxel_animation_world_apply_capture(std::uint64_t world,
                                         VoxelAnimationHandle player,
                                         const VoxelAnimationSample* samples,
                                         std::size_t count,
                                         const std::uint8_t* text,
                                         std::size_t text_length);

/** @brief Writes what a player exposes by value; returns zero when absent. */
std::uint32_t voxel_animation_player_state(std::uint64_t world,
                                           VoxelAnimationHandle player,
                                           VoxelAnimationPlayerState* state);
/** @brief Writes the strings of a player; length is the size needed. */
void voxel_animation_player_text(std::uint64_t world,
                                 VoxelAnimationHandle player,
                                 VoxelAnimationBuffer* buffer);
/** @brief Fills the arrays with the outputs of the latest advance. */
std::uint32_t voxel_animation_player_outputs(std::uint64_t world,
                                             VoxelAnimationHandle player,
                                             const VoxelAnimationOutputs* out);
/** @brief Adds a clip slot. */
void voxel_animation_player_add_clip(std::uint64_t world,
                                     VoxelAnimationHandle player,
                                     const std::uint8_t* name,
                                     std::size_t length,
                                     VoxelAnimationHandle clip);
/** @brief Removes a clip slot. */
void voxel_animation_player_remove_clip(std::uint64_t world,
                                        VoxelAnimationHandle player,
                                        const std::uint8_t* name,
                                        std::size_t length);
/** @brief Removes every clip slot. */
void voxel_animation_player_clear_clips(std::uint64_t world,
                                        VoxelAnimationHandle player);
/** @brief Enables or disables a player. */
void voxel_animation_player_set_enabled(std::uint64_t world,
                                        VoxelAnimationHandle player,
                                        std::uint32_t enabled);
/** @brief Sets the autoplay clip. */
void voxel_animation_player_set_autoplay(std::uint64_t world,
                                         VoxelAnimationHandle player,
                                         const std::uint8_t* name,
                                         std::size_t length);
/** @brief Sets the global speed multiplier. */
void voxel_animation_player_set_speed_scale(std::uint64_t world,
                                            VoxelAnimationHandle player,
                                            float scale);
/** @brief Sets the default blend time. */
void voxel_animation_player_set_default_blend_seconds(
    std::uint64_t world, VoxelAnimationHandle player, float seconds);
/** @brief Sets the blend time of a clip pair. */
void voxel_animation_player_set_blend_seconds(
    std::uint64_t world, VoxelAnimationHandle player, const std::uint8_t* from,
    std::size_t from_length, const std::uint8_t* to, std::size_t to_length,
    float seconds);
/** @brief The blend time of a clip pair. */
float voxel_animation_player_blend_seconds(
    std::uint64_t world, VoxelAnimationHandle player, const std::uint8_t* from,
    std::size_t from_length, const std::uint8_t* to, std::size_t to_length);
/** @brief Chains a clip after another. */
void voxel_animation_player_set_next(
    std::uint64_t world, VoxelAnimationHandle player, const std::uint8_t* from,
    std::size_t from_length, const std::uint8_t* to, std::size_t to_length);
/** @brief Starts playing a clip. */
void voxel_animation_player_play(std::uint64_t world,
                                 VoxelAnimationHandle player,
                                 const std::uint8_t* name, std::size_t length,
                                 const VoxelAnimationPlayOptions* options);
/** @brief Plays a clip after capturing the current pose. */
void voxel_animation_player_play_with_capture(
    std::uint64_t world, VoxelAnimationHandle player, const std::uint8_t* name,
    std::size_t length, float duration_seconds, std::uint32_t transition,
    std::uint32_t ease, const VoxelAnimationPlayOptions* options);
/** @brief Restricts playback to a section in seconds. */
void voxel_animation_player_set_section(std::uint64_t world,
                                        VoxelAnimationHandle player, float from,
                                        float to);
/** @brief Restricts playback to the section between two markers. */
void voxel_animation_player_set_section_with_markers(
    std::uint64_t world, VoxelAnimationHandle player, const std::uint8_t* from,
    std::size_t from_length, const std::uint8_t* to, std::size_t to_length);
/** @brief Removes the section restriction. */
void voxel_animation_player_reset_section(std::uint64_t world,
                                          VoxelAnimationHandle player);
/** @brief Turns automatic pose capture on or off. */
void voxel_animation_player_set_auto_capture(std::uint64_t world,
                                             VoxelAnimationHandle player,
                                             std::uint32_t capture);
/** @brief Sets the duration of automatic capture blends. */
void voxel_animation_player_set_auto_capture_duration(
    std::uint64_t world, VoxelAnimationHandle player, float seconds);
/** @brief Sets the easing of automatic capture blends. */
void voxel_animation_player_set_auto_capture_easing(std::uint64_t world,
                                                    VoxelAnimationHandle player,
                                                    std::uint32_t transition,
                                                    std::uint32_t ease);
/** @brief Sets the target whose motion is extracted. */
void voxel_animation_player_set_root_motion_target(std::uint64_t world,
                                                   VoxelAnimationHandle player,
                                                   const std::uint8_t* target,
                                                   std::size_t length);
/** @brief Clears the root motion and its total. */
void voxel_animation_player_reset_root_motion(std::uint64_t world,
                                              VoxelAnimationHandle player);
/** @brief Queues a clip. */
void voxel_animation_player_queue(std::uint64_t world,
                                  VoxelAnimationHandle player,
                                  const std::uint8_t* name, std::size_t length);
/** @brief Empties the queue. */
void voxel_animation_player_clear_queue(std::uint64_t world,
                                        VoxelAnimationHandle player);
/** @brief Pauses a player. */
void voxel_animation_player_pause(std::uint64_t world,
                                  VoxelAnimationHandle player);
/** @brief Stops a player; the position is kept when keep_state is nonzero. */
void voxel_animation_player_stop(std::uint64_t world,
                                 VoxelAnimationHandle player,
                                 std::uint32_t keep_state);
/** @brief Moves the playback position. */
void voxel_animation_player_seek(std::uint64_t world,
                                 VoxelAnimationHandle player, float seconds);

} // extern "C"

static_assert(sizeof(VoxelAnimationHandle) == 8);
static_assert(sizeof(VoxelAnimationKey) == 52);
static_assert(sizeof(VoxelAnimationTrack) == 24);
static_assert(sizeof(VoxelAnimationMarker) == 12);
static_assert(sizeof(VoxelAnimationClipShape) == 72);
static_assert(sizeof(VoxelAnimationSample) == 44);
static_assert(sizeof(VoxelAnimationTrigger) == 28);
static_assert(sizeof(VoxelAnimationStatusChange) == 12);
static_assert(sizeof(VoxelAnimationPlayOptions) == 12);
static_assert(sizeof(VoxelAnimationRange) == 20);
static_assert(sizeof(VoxelAnimationPlayerState) == 128);
static_assert(sizeof(VoxelAnimationOutputs) == 64);
static_assert(sizeof(VoxelAnimationBuffer) == 24);

namespace voxel {

/**
 * @brief Converts a key to its bridge layout without an event name.
 * @param key Key to convert.
 * @return The bridge key; its event span is empty.
 */
[[nodiscard]] inline VoxelAnimationKey
animation_bridge_key(const AnimationKey& key) noexcept {
    return VoxelAnimationKey{
        key.time,
        {key.vector.x, key.vector.y, key.vector.z},
        {key.rotation.x, key.rotation.y, key.rotation.z, key.rotation.w},
        key.flag ? 1U : 0U,
        static_cast<std::uint32_t>(key.easing.transition),
        static_cast<std::uint32_t>(key.easing.ease),
        0,
        0};
}

} // namespace voxel
