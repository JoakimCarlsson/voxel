#pragma once

#include <cstdint>
#include <string>
#include <string_view>
#include <voxel/handle.hpp>
#include <voxel/math.hpp>

namespace voxel {

/** @brief A count of audio frames. */
struct AudioFrames {
    std::int64_t value{};

    /**
     * @brief Compares frame counts.
     * @return True when equal.
     */
    [[nodiscard]] constexpr bool
    operator==(const AudioFrames&) const noexcept = default;
    /**
     * @brief Orders frame counts.
     * @return The ordering.
     */
    [[nodiscard]] constexpr auto
    operator<=>(const AudioFrames&) const noexcept = default;
};

/**
 * @brief Adds two frame counts.
 * @param a First count.
 * @param b Second count.
 * @return The sum.
 */
[[nodiscard]] constexpr AudioFrames operator+(AudioFrames a,
                                              AudioFrames b) noexcept {
    return AudioFrames{a.value + b.value};
}

/**
 * @brief Subtracts a frame count.
 * @param a Count to subtract from.
 * @param b Count to subtract.
 * @return The difference.
 */
[[nodiscard]] constexpr AudioFrames operator-(AudioFrames a,
                                              AudioFrames b) noexcept {
    return AudioFrames{a.value - b.value};
}

/**
 * @brief Converts seconds to frames.
 * @param seconds Duration.
 * @param sample_rate Sample rate in hertz.
 * @return Frame count.
 */
[[nodiscard]] AudioFrames audio_frames_from_seconds(double seconds,
                                                    std::uint32_t sample_rate);
/**
 * @brief Converts frames to seconds.
 * @param frames Frame count.
 * @param sample_rate Sample rate in hertz.
 * @return Duration in seconds.
 */
[[nodiscard]] double audio_seconds_from_frames(AudioFrames frames,
                                               std::uint32_t sample_rate);

/** @brief Identifier of a mixing bus, derived from its name. */
struct AudioBusId {
    std::uint32_t value{};

    /**
     * @brief Tells whether the identifier names a bus.
     * @return True when nonzero.
     */
    [[nodiscard]] constexpr bool valid() const noexcept {
        return value != 0;
    }
    /**
     * @brief Compares identifiers.
     * @return True when equal.
     */
    [[nodiscard]] constexpr bool
    operator==(const AudioBusId&) const noexcept = default;
};

/**
 * @brief Hashes a bus name into an identifier.
 * @param name Bus name.
 * @return The identifier.
 */
[[nodiscard]] AudioBusId audio_bus_id(std::string_view name) noexcept;

namespace audio_buses {

inline constexpr std::string_view master = "master";
inline constexpr std::string_view music = "music";
inline constexpr std::string_view effects = "effects";
inline constexpr std::string_view ambient = "ambient";
inline constexpr std::string_view ui = "ui";

} // namespace audio_buses

/** @brief Distance attenuation curve of a source. */
enum class AudioRolloff : std::uint8_t { InverseDistance, Linear, None };

/**
 * @brief Returns the serialized key for a rolloff.
 * @param rolloff Rolloff curve.
 * @return Stable text key.
 */
[[nodiscard]] std::string_view audio_rolloff_key(AudioRolloff rolloff) noexcept;
/**
 * @brief Parses a rolloff from its serialized key.
 * @param key Text key.
 * @return Matching rolloff, or the default when unknown.
 */
[[nodiscard]] AudioRolloff
audio_rolloff_from_key(std::string_view key) noexcept;

/** @brief How a clip is loaded for playback. */
enum class AudioStreamPolicy : std::uint8_t { Automatic, Decompressed, Stream };

/**
 * @brief Returns the serialized key for a stream policy.
 * @param policy Stream policy.
 * @return Stable text key.
 */
[[nodiscard]] std::string_view
audio_stream_policy_key(AudioStreamPolicy policy) noexcept;
/**
 * @brief Parses a stream policy from its serialized key.
 * @param key Text key.
 * @return Matching policy, or the default when unknown.
 */
[[nodiscard]] AudioStreamPolicy
audio_stream_policy_from_key(std::string_view key) noexcept;

/** @brief Lifecycle state of a playback. */
enum class AudioPlaybackState : std::uint8_t {
    Invalid,
    Playing,
    Paused,
    Finished,
};

/** @brief State, virtualization and position of a playback. */
struct AudioPlaybackStatus {
    AudioPlaybackState state{AudioPlaybackState::Invalid};
    bool virtualized{};
    AudioFrames position{};

    /**
     * @brief Tells whether the playback is playing.
     * @return True when playing.
     */
    [[nodiscard]] constexpr bool playing() const noexcept {
        return state == AudioPlaybackState::Playing;
    }
    /**
     * @brief Compares all members.
     * @return True when every member is equal.
     */
    [[nodiscard]] constexpr bool
    operator==(const AudioPlaybackStatus&) const noexcept = default;
};

/** @brief Distance range and rolloff of a source. */
struct AudioAttenuation {
    AudioRolloff rolloff{AudioRolloff::InverseDistance};
    float minimum_distance{1.0F};
    float maximum_distance{100.0F};

    /**
     * @brief Compares all members.
     * @return True when every member is equal.
     */
    [[nodiscard]] constexpr bool
    operator==(const AudioAttenuation&) const noexcept = default;
};

/** @brief Directional cone of a source. */
struct AudioCone {
    float inner_degrees{360.0F};
    float outer_degrees{360.0F};
    float outer_gain{0.0F};

    /**
     * @brief Tells whether the cone narrows the sound.
     * @return True when the outer angle is under 360 degrees.
     */
    [[nodiscard]] constexpr bool directional() const noexcept {
        return outer_degrees < 360.0F;
    }
    /**
     * @brief Compares all members.
     * @return True when every member is equal.
     */
    [[nodiscard]] constexpr bool
    operator==(const AudioCone&) const noexcept = default;
};

/** @brief Parameters of a fire-and-forget sound. */
struct AudioOneShot {
    AudioResourceHandle resource{};
    Vec3 position{};
    Vec3 velocity{};
    bool spatial{true};
    AudioBusId bus{};
    float gain{1.0F};
    float pitch{1.0F};
    std::int32_t priority{};
    float reverb_send{};
    AudioAttenuation attenuation{};
};

/** @brief Gain, mute and filter settings of a bus. */
struct AudioBusSettings {
    float gain{1.0F};
    bool muted{};
    float low_pass{1.0F};
    float reverb_send{};

    /**
     * @brief Compares all members.
     * @return True when every member is equal.
     */
    [[nodiscard]] constexpr bool
    operator==(const AudioBusSettings&) const noexcept = default;
};

/** @brief Per-bus values of a mix. */
struct AudioMixBus {
    AudioBusId bus{};
    float gain{1.0F};
    float low_pass{1.0F};
    float reverb_send{};

    /**
     * @brief Compares all members.
     * @return True when every member is equal.
     */
    [[nodiscard]] constexpr bool
    operator==(const AudioMixBus&) const noexcept = default;
};

/** @brief Reverb parameters. */
struct AudioReverb {
    float send{};
    float decay_seconds{1.2F};
    float damping{0.5F};

    /**
     * @brief Compares all members.
     * @return True when every member is equal.
     */
    [[nodiscard]] constexpr bool
    operator==(const AudioReverb&) const noexcept = default;
};

/** @brief Counters describing one audio update. */
struct AudioStats {
    std::size_t sources{};
    std::size_t voices{};
    std::size_t audible_voices{};
    std::size_t virtual_voices{};
    std::size_t stolen_voices{};
    std::size_t dropped_commands{};
    std::size_t obstruction_queries{};
    std::uint64_t rendered_frames{};
};

/**
 * @brief Converts decibels to linear gain.
 * @param decibels Level in decibels.
 * @return Linear gain.
 */
[[nodiscard]] float audio_decibels_to_gain(float decibels) noexcept;
/**
 * @brief Converts linear gain to decibels.
 * @param gain Linear gain.
 * @return Level in decibels.
 */
[[nodiscard]] float audio_gain_to_decibels(float gain) noexcept;

inline constexpr std::uint32_t audio_default_sample_rate = 48000;
inline constexpr std::uint32_t audio_channel_count = 2;
inline constexpr std::uint32_t audio_default_voice_budget = 64;

} // namespace voxel
