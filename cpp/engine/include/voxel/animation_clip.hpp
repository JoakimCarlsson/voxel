#pragma once

#include <cstdint>
#include <filesystem>
#include <span>
#include <string>
#include <string_view>
#include <vector>
#include <voxel/guid.hpp>
#include <voxel/math.hpp>

namespace voxel {

inline constexpr std::uint32_t animation_clip_format_version = 1;
inline constexpr std::string_view animation_clip_extension = ".anim";
inline constexpr float animation_default_step_seconds = 1.0F / 30.0F;

/** @brief Kind of property an animation track drives. */
enum class AnimationTrackKind : std::uint8_t {
    Position,
    Rotation,
    Scale,
    Active,
    Event
};

/** @brief How values are interpolated between keys. */
enum class AnimationInterpolation : std::uint8_t { Nearest, Linear, Cubic };

/** @brief How a clip repeats when playback passes its end. */
enum class AnimationLoopMode : std::uint8_t { None, Linear, PingPong };

/** @brief Easing family used to shape a blend. */
enum class AnimationTransition : std::uint8_t {
    Linear,
    Sine,
    Quad,
    Cubic,
    Expo,
    Circ,
    Back
};

/** @brief Direction in which an easing transition is applied. */
enum class AnimationEase : std::uint8_t { In, Out, InOut, OutIn };

/** @brief Easing family and direction pair. */
struct AnimationEasing {
    AnimationTransition transition{AnimationTransition::Linear};
    AnimationEase ease{AnimationEase::InOut};

    /**
     * @brief Compares transition and ease.
     * @return True when both members are equal.
     */
    [[nodiscard]] bool
    operator==(const AnimationEasing&) const noexcept = default;
};

inline constexpr Vec3 animation_default_scale{1.0F, 1.0F, 1.0F};

/**
 * @brief Returns the serialized key for a track kind.
 * @param kind Track kind.
 * @return Stable text key.
 */
[[nodiscard]] std::string_view
animation_track_kind_key(AnimationTrackKind kind) noexcept;
/**
 * @brief Parses a track kind from its serialized key.
 * @param key Text key.
 * @return Matching kind, or the default kind when unknown.
 */
[[nodiscard]] AnimationTrackKind
animation_track_kind_from_key(std::string_view key) noexcept;
/**
 * @brief Returns the serialized key for an interpolation mode.
 * @param interpolation Interpolation mode.
 * @return Stable text key.
 */
[[nodiscard]] std::string_view
animation_interpolation_key(AnimationInterpolation interpolation) noexcept;
/**
 * @brief Parses an interpolation mode from its serialized key.
 * @param key Text key.
 * @return Matching mode, or the default mode when unknown.
 */
[[nodiscard]] AnimationInterpolation
animation_interpolation_from_key(std::string_view key) noexcept;
/**
 * @brief Returns the serialized key for a loop mode.
 * @param mode Loop mode.
 * @return Stable text key.
 */
[[nodiscard]] std::string_view
animation_loop_mode_key(AnimationLoopMode mode) noexcept;
/**
 * @brief Parses a loop mode from its serialized key.
 * @param key Text key.
 * @return Matching mode, or the default mode when unknown.
 */
[[nodiscard]] AnimationLoopMode
animation_loop_mode_from_key(std::string_view key) noexcept;
/**
 * @brief Returns the serialized key for a transition.
 * @param transition Transition family.
 * @return Stable text key.
 */
[[nodiscard]] std::string_view
animation_transition_key(AnimationTransition transition) noexcept;
/**
 * @brief Parses a transition from its serialized key.
 * @param key Text key.
 * @return Matching transition, or the default when unknown.
 */
[[nodiscard]] AnimationTransition
animation_transition_from_key(std::string_view key) noexcept;
/**
 * @brief Returns the serialized key for an ease direction.
 * @param ease Ease direction.
 * @return Stable text key.
 */
[[nodiscard]] std::string_view animation_ease_key(AnimationEase ease) noexcept;
/**
 * @brief Parses an ease direction from its serialized key.
 * @param key Text key.
 * @return Matching direction, or the default when unknown.
 */
[[nodiscard]] AnimationEase
animation_ease_from_key(std::string_view key) noexcept;
/**
 * @brief Tells whether a track kind stores its value in the key vector.
 * @param kind Track kind.
 * @return True for position and scale tracks.
 */
[[nodiscard]] bool animation_track_is_vector(AnimationTrackKind kind) noexcept;
/**
 * @brief Returns the value a vector track holds when it has no keys.
 * @param kind Vector track kind.
 * @return Rest position or scale.
 */
[[nodiscard]] Vec3
animation_track_rest_vector(AnimationTrackKind kind) noexcept;
/**
 * @brief Evaluates an easing curve.
 * @param blend Linear progress, clamped to 0..1.
 * @param easing Transition and direction.
 * @return Eased progress.
 */
[[nodiscard]] float animation_ease_curve(float blend,
                                         AnimationEasing easing) noexcept;

/** @brief One keyframe on an animation track. */
struct AnimationKey {
    float time{};
    Vec3 vector{};
    Quat rotation{};
    bool flag{true};
    std::string event{};
    AnimationEasing easing{};

    /**
     * @brief Compares all key members.
     * @return True when every member is equal.
     */
    [[nodiscard]] bool operator==(const AnimationKey&) const noexcept = default;
};

/** @brief A timeline of keys targeting one property of one entity. */
struct AnimationTrack {
    AnimationTrackKind kind{AnimationTrackKind::Position};
    AnimationInterpolation interpolation{AnimationInterpolation::Linear};
    std::string target;
    bool enabled{true};
    std::vector<AnimationKey> keys;

    /**
     * @brief Compares all track members.
     * @return True when every member is equal.
     */
    [[nodiscard]] bool
    operator==(const AnimationTrack&) const noexcept = default;
};

/** @brief A named time on a clip. */
struct AnimationMarker {
    std::string name;
    float time{};

    /**
     * @brief Compares name and time.
     * @return True when both are equal.
     */
    [[nodiscard]] bool
    operator==(const AnimationMarker&) const noexcept = default;
};

/** @brief An authored animation clip with its tracks and markers. */
struct AnimationClipAsset {
    Guid id{};
    std::string name;
    float duration_seconds{1.0F};
    AnimationLoopMode loop{AnimationLoopMode::None};
    float step_seconds{animation_default_step_seconds};
    std::vector<AnimationTrack> tracks;
    std::vector<AnimationMarker> markers;

    /**
     * @brief Compares all clip members.
     * @return True when every member is equal.
     */
    [[nodiscard]] bool
    operator==(const AnimationClipAsset&) const noexcept = default;
};

/** @brief Sorts a track's keys by time. */
void sort_animation_keys(AnimationTrack& track);
/**
 * @brief Inserts a key, replacing any key at the same time.
 * @param track Track to edit.
 * @param key Key to store.
 * @return Index of the stored key.
 */
std::size_t set_animation_key(AnimationTrack& track, AnimationKey key);
/**
 * @brief Removes the key at a time.
 * @param track Track to edit.
 * @param time Key time in seconds.
 * @return True when a key was removed.
 */
bool erase_animation_key(AnimationTrack& track, float time);
/**
 * @brief Finds the key at a time within a small tolerance.
 * @param track Track to search.
 * @param time Key time in seconds.
 * @return Key index, or the key count when none matches.
 */
[[nodiscard]] std::size_t find_animation_key(const AnimationTrack& track,
                                             float time) noexcept;

/** @brief Sorts a clip's markers by time. */
void sort_animation_markers(AnimationClipAsset& clip);
/**
 * @brief Adds a marker, replacing any marker with the same name.
 * @param clip Clip to edit.
 * @param marker Marker to store.
 */
void set_animation_marker(AnimationClipAsset& clip, AnimationMarker marker);
/**
 * @brief Removes the marker with a name.
 * @param clip Clip to edit.
 * @param name Marker name.
 * @return True when a marker was removed.
 */
bool erase_animation_marker(AnimationClipAsset& clip, std::string_view name);
/**
 * @brief Finds a marker by name.
 * @param clip Clip to search.
 * @param name Marker name.
 * @return Pointer to the marker, or null when absent.
 */
[[nodiscard]] const AnimationMarker*
find_animation_marker(const AnimationClipAsset& clip,
                      std::string_view name) noexcept;

/**
 * @brief Samples a vector track at a time.
 * @param track Track to sample.
 * @param time Time in seconds.
 * @param fallback Value returned when the track has no keys.
 * @return Interpolated vector.
 */
[[nodiscard]] Vec3 sample_animation_vector(const AnimationTrack& track,
                                           float time, Vec3 fallback) noexcept;
/**
 * @brief Samples a rotation track at a time.
 * @param track Track to sample.
 * @param time Time in seconds.
 * @param fallback Value returned when the track has no keys.
 * @return Interpolated rotation.
 */
[[nodiscard]] Quat sample_animation_rotation(const AnimationTrack& track,
                                             float time,
                                             Quat fallback) noexcept;
/**
 * @brief Samples an active track at a time.
 * @param track Track to sample.
 * @param time Time in seconds.
 * @param fallback Value returned when the track has no keys.
 * @return Flag of the key at or before the time.
 */
[[nodiscard]] bool sample_animation_flag(const AnimationTrack& track,
                                         float time, bool fallback) noexcept;

/** @brief A span of playback time, possibly wrapping across a loop. */
struct AnimationRange {
    float from{};
    float to{};
    float low{};
    float high{};
    bool wrapped{};
};

/**
 * @brief Collects the keys passed over by a playback range.
 * @param track Track to scan.
 * @param range Time span covered since the last update.
 * @return Indices of the keys inside the range, in playback order.
 */
[[nodiscard]] std::vector<std::size_t>
animation_keys_in_range(const AnimationTrack& track,
                        const AnimationRange& range);

/**
 * @brief Serializes a clip to JSON text.
 * @param clip Clip to write.
 * @return Document text.
 */
[[nodiscard]] std::string
write_animation_clip_text(const AnimationClipAsset& clip);
/**
 * @brief Parses a clip from JSON text.
 * @param source Document text.
 * @return The parsed clip.
 */
[[nodiscard]] AnimationClipAsset
read_animation_clip_text(std::string_view source);
/**
 * @brief Loads a clip from a file.
 * @param path Path of the .anim file.
 * @return The parsed clip.
 */
[[nodiscard]] AnimationClipAsset
load_animation_clip(const std::filesystem::path& path);
/**
 * @brief Saves a clip to a file.
 * @param clip Clip to write.
 * @param path Destination path.
 * @param backup_directory Directory for backups of the replaced file.
 * @return Identifier stored with the clip.
 */
Guid save_animation_clip(const AnimationClipAsset& clip,
                         const std::filesystem::path& path,
                         const std::filesystem::path& backup_directory = {});

/**
 * @brief Checks a clip for authoring problems.
 * @param clip Clip to validate.
 * @return One message per problem, empty when valid.
 */
[[nodiscard]] std::vector<std::string>
validate_animation_clip(const AnimationClipAsset& clip);

} // namespace voxel
