#include <algorithm>
#include <cmath>
#include <voxel/audio.hpp>

namespace voxel {
namespace {

constexpr std::uint32_t fnv_offset = 2166136261u;
constexpr std::uint32_t fnv_prime = 16777619u;

} // namespace

AudioFrames audio_frames_from_seconds(double seconds,
                                      std::uint32_t sample_rate) {
    if (seconds <= 0.0 || sample_rate == 0) {
        return AudioFrames{};
    }
    return AudioFrames{static_cast<std::int64_t>(
        std::llround(seconds * static_cast<double>(sample_rate)))};
}

double audio_seconds_from_frames(AudioFrames frames,
                                 std::uint32_t sample_rate) {
    if (sample_rate == 0) {
        return 0.0;
    }
    return static_cast<double>(frames.value) / static_cast<double>(sample_rate);
}

AudioBusId audio_bus_id(std::string_view name) noexcept {
    std::uint32_t hash = fnv_offset;
    for (const char character : name) {
        hash ^= static_cast<std::uint32_t>(static_cast<unsigned char>(
            character >= 'A' && character <= 'Z' ? character + ('a' - 'A')
                                                 : character));
        hash *= fnv_prime;
    }
    return AudioBusId{hash == 0 ? fnv_prime : hash};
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
    if (decibels <= -80.0F) {
        return 0.0F;
    }
    return std::pow(10.0F, decibels / 20.0F);
}

float audio_gain_to_decibels(float gain) noexcept {
    if (gain <= 0.0F) {
        return -80.0F;
    }
    return std::max(-80.0F, 20.0F * std::log10(gain));
}

} // namespace voxel
