#pragma once

#include <cstdint>
#include <string>
#include <string_view>
#include <voxel/handle.hpp>
#include <voxel/math.hpp>

namespace voxel {

struct AudioFrames {
    std::int64_t value{};

    [[nodiscard]] constexpr bool
    operator==(const AudioFrames&) const noexcept = default;
    [[nodiscard]] constexpr auto
    operator<=>(const AudioFrames&) const noexcept = default;
};

[[nodiscard]] constexpr AudioFrames operator+(AudioFrames a,
                                              AudioFrames b) noexcept {
    return AudioFrames{a.value + b.value};
}

[[nodiscard]] constexpr AudioFrames operator-(AudioFrames a,
                                              AudioFrames b) noexcept {
    return AudioFrames{a.value - b.value};
}

[[nodiscard]] AudioFrames audio_frames_from_seconds(double seconds,
                                                    std::uint32_t sample_rate);
[[nodiscard]] double audio_seconds_from_frames(AudioFrames frames,
                                               std::uint32_t sample_rate);

struct AudioBusId {
    std::uint32_t value{};

    [[nodiscard]] constexpr bool valid() const noexcept {
        return value != 0;
    }
    [[nodiscard]] constexpr bool
    operator==(const AudioBusId&) const noexcept = default;
};

[[nodiscard]] AudioBusId audio_bus_id(std::string_view name) noexcept;

namespace audio_buses {

inline constexpr std::string_view master = "master";
inline constexpr std::string_view music = "music";
inline constexpr std::string_view effects = "effects";
inline constexpr std::string_view ambient = "ambient";
inline constexpr std::string_view ui = "ui";

} // namespace audio_buses

enum class AudioRolloff : std::uint8_t { InverseDistance, Linear, None };

[[nodiscard]] std::string_view audio_rolloff_key(AudioRolloff rolloff) noexcept;
[[nodiscard]] AudioRolloff
audio_rolloff_from_key(std::string_view key) noexcept;

enum class AudioStreamPolicy : std::uint8_t { Automatic, Decompressed, Stream };

[[nodiscard]] std::string_view
audio_stream_policy_key(AudioStreamPolicy policy) noexcept;
[[nodiscard]] AudioStreamPolicy
audio_stream_policy_from_key(std::string_view key) noexcept;

enum class AudioPlaybackState : std::uint8_t {
    Invalid,
    Playing,
    Paused,
    Finished,
};

struct AudioPlaybackStatus {
    AudioPlaybackState state{AudioPlaybackState::Invalid};
    bool virtualized{};
    AudioFrames position{};

    [[nodiscard]] constexpr bool playing() const noexcept {
        return state == AudioPlaybackState::Playing;
    }
    [[nodiscard]] constexpr bool
    operator==(const AudioPlaybackStatus&) const noexcept = default;
};

struct AudioAttenuation {
    AudioRolloff rolloff{AudioRolloff::InverseDistance};
    float minimum_distance{1.0F};
    float maximum_distance{100.0F};

    [[nodiscard]] constexpr bool
    operator==(const AudioAttenuation&) const noexcept = default;
};

struct AudioCone {
    float inner_degrees{360.0F};
    float outer_degrees{360.0F};
    float outer_gain{0.0F};

    [[nodiscard]] constexpr bool directional() const noexcept {
        return outer_degrees < 360.0F;
    }
    [[nodiscard]] constexpr bool
    operator==(const AudioCone&) const noexcept = default;
};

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

struct AudioBusSettings {
    float gain{1.0F};
    bool muted{};
    float low_pass{1.0F};
    float reverb_send{};

    [[nodiscard]] constexpr bool
    operator==(const AudioBusSettings&) const noexcept = default;
};

struct AudioMixBus {
    AudioBusId bus{};
    float gain{1.0F};
    float low_pass{1.0F};
    float reverb_send{};

    [[nodiscard]] constexpr bool
    operator==(const AudioMixBus&) const noexcept = default;
};

struct AudioReverb {
    float send{};
    float decay_seconds{1.2F};
    float damping{0.5F};

    [[nodiscard]] constexpr bool
    operator==(const AudioReverb&) const noexcept = default;
};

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

[[nodiscard]] float audio_decibels_to_gain(float decibels) noexcept;
[[nodiscard]] float audio_gain_to_decibels(float gain) noexcept;

inline constexpr std::uint32_t audio_default_sample_rate = 48000;
inline constexpr std::uint32_t audio_channel_count = 2;
inline constexpr std::uint32_t audio_default_voice_budget = 64;

} // namespace voxel
