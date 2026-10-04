#include "audio/audio_bridge.hpp"

#include <voxel/audio.hpp>

namespace voxel {
AudioFrames audio_frames_from_seconds(double seconds,
                                      std::uint32_t sample_rate) {
    return AudioFrames{voxel_audio_frames_from_seconds(seconds, sample_rate)};
}

double audio_seconds_from_frames(AudioFrames frames,
                                 std::uint32_t sample_rate) {
    return voxel_audio_seconds_from_frames(frames.value, sample_rate);
}

AudioBusId audio_bus_id(std::string_view name) noexcept {
    return AudioBusId{voxel_audio_bus_id(
        reinterpret_cast<const std::uint8_t*>(name.data()), name.size())};
}

std::string_view audio_rolloff_key(AudioRolloff rolloff) noexcept {
    switch (rolloff) {
    case AudioRolloff::Linear:
        return "linear";
    case AudioRolloff::None:
        return "none";
    case AudioRolloff::InverseDistance:
        break;
    }
    return "inverse";
}

AudioRolloff audio_rolloff_from_key(std::string_view key) noexcept {
    if (key == "linear") {
        return AudioRolloff::Linear;
    }
    if (key == "none") {
        return AudioRolloff::None;
    }
    return AudioRolloff::InverseDistance;
}

std::string_view audio_stream_policy_key(AudioStreamPolicy policy) noexcept {
    switch (policy) {
    case AudioStreamPolicy::Decompressed:
        return "decompressed";
    case AudioStreamPolicy::Stream:
        return "stream";
    case AudioStreamPolicy::Automatic:
        break;
    }
    return "automatic";
}

AudioStreamPolicy audio_stream_policy_from_key(std::string_view key) noexcept {
    if (key == "decompressed") {
        return AudioStreamPolicy::Decompressed;
    }
    if (key == "stream") {
        return AudioStreamPolicy::Stream;
    }
    return AudioStreamPolicy::Automatic;
}

float audio_decibels_to_gain(float decibels) noexcept {
    return voxel_audio_decibels_to_gain(decibels);
}

float audio_gain_to_decibels(float gain) noexcept {
    return voxel_audio_gain_to_decibels(gain);
}

} // namespace voxel
