#include "assets/document_bridge.hpp"
#include "scene/animation_bridge.hpp"

#include <algorithm>
#include <cmath>
#include <string>
#include <utility>
#include <voxel/animation_clip.hpp>

namespace voxel {
namespace {

/**
 * @brief Converts the keys of a track to their bridge layout.
 * @param track Track to convert.
 * @return The bridge keys, which carry no event names.
 */
[[nodiscard]] std::vector<VoxelAnimationKey>
bridge_keys(const AnimationTrack& track) {
    std::vector<VoxelAnimationKey> keys;
    keys.reserve(track.keys.size());
    for (const AnimationKey& key : track.keys) {
        keys.push_back(animation_bridge_key(key));
    }
    return keys;
}

} // namespace

std::string_view animation_track_kind_key(AnimationTrackKind kind) noexcept {
    switch (kind) {
    case AnimationTrackKind::Rotation:
        return "rotation";
    case AnimationTrackKind::Scale:
        return "scale";
    case AnimationTrackKind::Active:
        return "active";
    case AnimationTrackKind::Event:
        return "event";
    case AnimationTrackKind::Position:
        break;
    }
    return "position";
}

AnimationTrackKind
animation_track_kind_from_key(std::string_view key) noexcept {
    if (key == "rotation") {
        return AnimationTrackKind::Rotation;
    }
    if (key == "scale") {
        return AnimationTrackKind::Scale;
    }
    if (key == "active") {
        return AnimationTrackKind::Active;
    }
    if (key == "event") {
        return AnimationTrackKind::Event;
    }
    return AnimationTrackKind::Position;
}

std::string_view
animation_interpolation_key(AnimationInterpolation interpolation) noexcept {
    switch (interpolation) {
    case AnimationInterpolation::Nearest:
        return "nearest";
    case AnimationInterpolation::Cubic:
        return "cubic";
    case AnimationInterpolation::Linear:
        break;
    }
    return "linear";
}

AnimationInterpolation
animation_interpolation_from_key(std::string_view key) noexcept {
    if (key == "nearest") {
        return AnimationInterpolation::Nearest;
    }
    if (key == "cubic") {
        return AnimationInterpolation::Cubic;
    }
    return AnimationInterpolation::Linear;
}

std::string_view animation_loop_mode_key(AnimationLoopMode mode) noexcept {
    switch (mode) {
    case AnimationLoopMode::Linear:
        return "linear";
    case AnimationLoopMode::PingPong:
        return "pingpong";
    case AnimationLoopMode::None:
        break;
    }
    return "none";
}

AnimationLoopMode animation_loop_mode_from_key(std::string_view key) noexcept {
    if (key == "linear") {
        return AnimationLoopMode::Linear;
    }
    if (key == "pingpong") {
        return AnimationLoopMode::PingPong;
    }
    return AnimationLoopMode::None;
}

std::string_view
animation_transition_key(AnimationTransition transition) noexcept {
    switch (transition) {
    case AnimationTransition::Sine:
        return "sine";
    case AnimationTransition::Quad:
        return "quad";
    case AnimationTransition::Cubic:
        return "cubic";
    case AnimationTransition::Expo:
        return "expo";
    case AnimationTransition::Circ:
        return "circ";
    case AnimationTransition::Back:
        return "back";
    case AnimationTransition::Linear:
        break;
    }
    return "linear";
}

AnimationTransition
animation_transition_from_key(std::string_view key) noexcept {
    if (key == "sine") {
        return AnimationTransition::Sine;
    }
    if (key == "quad") {
        return AnimationTransition::Quad;
    }
    if (key == "cubic") {
        return AnimationTransition::Cubic;
    }
    if (key == "expo") {
        return AnimationTransition::Expo;
    }
    if (key == "circ") {
        return AnimationTransition::Circ;
    }
    if (key == "back") {
        return AnimationTransition::Back;
    }
    return AnimationTransition::Linear;
}

std::string_view animation_ease_key(AnimationEase ease) noexcept {
    switch (ease) {
    case AnimationEase::In:
        return "in";
    case AnimationEase::Out:
        return "out";
    case AnimationEase::OutIn:
        return "out_in";
    case AnimationEase::InOut:
        break;
    }
    return "in_out";
}

AnimationEase animation_ease_from_key(std::string_view key) noexcept {
    if (key == "in") {
        return AnimationEase::In;
    }
    if (key == "out") {
        return AnimationEase::Out;
    }
    if (key == "out_in") {
        return AnimationEase::OutIn;
    }
    return AnimationEase::InOut;
}

bool animation_track_is_vector(AnimationTrackKind kind) noexcept {
    return kind == AnimationTrackKind::Position ||
           kind == AnimationTrackKind::Scale;
}

Vec3 animation_track_rest_vector(AnimationTrackKind kind) noexcept {
    return kind == AnimationTrackKind::Scale ? animation_default_scale : Vec3{};
}

float animation_ease_curve(float blend, AnimationEasing easing) noexcept {
    return voxel_animation_ease_curve(
        blend, static_cast<std::uint32_t>(easing.transition),
        static_cast<std::uint32_t>(easing.ease));
}

void sort_animation_markers(AnimationClipAsset& clip) {
    std::ranges::stable_sort(clip.markers, [](const AnimationMarker& left,
                                              const AnimationMarker& right) {
        return left.time < right.time;
    });
}

void set_animation_marker(AnimationClipAsset& clip, AnimationMarker marker) {
    for (AnimationMarker& candidate : clip.markers) {
        if (candidate.name == marker.name) {
            candidate.time = marker.time;
            sort_animation_markers(clip);
            return;
        }
    }
    clip.markers.push_back(std::move(marker));
    sort_animation_markers(clip);
}

bool erase_animation_marker(AnimationClipAsset& clip, std::string_view name) {
    const std::size_t before = clip.markers.size();
    std::erase_if(clip.markers, [name](const AnimationMarker& candidate) {
        return candidate.name == name;
    });
    return clip.markers.size() != before;
}

const AnimationMarker* find_animation_marker(const AnimationClipAsset& clip,
                                             std::string_view name) noexcept {
    for (const AnimationMarker& candidate : clip.markers) {
        if (candidate.name == name) {
            return &candidate;
        }
    }
    return nullptr;
}

void sort_animation_keys(AnimationTrack& track) {
    std::ranges::stable_sort(
        track.keys, [](const AnimationKey& left, const AnimationKey& right) {
            return left.time < right.time;
        });
}

std::size_t find_animation_key(const AnimationTrack& track,
                               float time) noexcept {
    for (std::size_t index = 0; index < track.keys.size(); ++index) {
        if (std::abs(track.keys[index].time - time) <= 1e-4F) {
            return index;
        }
    }
    return track.keys.size();
}

std::size_t set_animation_key(AnimationTrack& track, AnimationKey key) {
    const std::size_t found = find_animation_key(track, key.time);
    if (found != track.keys.size()) {
        track.keys[found] = std::move(key);
        return found;
    }
    track.keys.push_back(std::move(key));
    sort_animation_keys(track);
    return find_animation_key(track, track.keys.back().time);
}

bool erase_animation_key(AnimationTrack& track, float time) {
    const std::size_t found = find_animation_key(track, time);
    if (found == track.keys.size()) {
        return false;
    }
    track.keys.erase(track.keys.begin() + static_cast<std::ptrdiff_t>(found));
    return true;
}

Vec3 sample_animation_vector(const AnimationTrack& track, float time,
                             Vec3 fallback) noexcept {
    const std::vector<VoxelAnimationKey> keys = bridge_keys(track);
    const float rest[3] = {fallback.x, fallback.y, fallback.z};
    float result[3] = {};
    voxel_animation_sample_vector(
        keys.data(), keys.size(),
        static_cast<std::uint32_t>(track.interpolation), time, &rest, &result);
    return Vec3{result[0], result[1], result[2]};
}

Quat sample_animation_rotation(const AnimationTrack& track, float time,
                               Quat fallback) noexcept {
    const std::vector<VoxelAnimationKey> keys = bridge_keys(track);
    const float rest[4] = {fallback.x, fallback.y, fallback.z, fallback.w};
    float result[4] = {};
    voxel_animation_sample_rotation(
        keys.data(), keys.size(),
        static_cast<std::uint32_t>(track.interpolation), time, &rest, &result);
    return Quat{result[0], result[1], result[2], result[3]};
}

bool sample_animation_flag(const AnimationTrack& track, float time,
                           bool fallback) noexcept {
    const std::vector<VoxelAnimationKey> keys = bridge_keys(track);
    return voxel_animation_sample_flag(keys.data(), keys.size(), time,
                                       fallback ? 1U : 0U) != 0;
}

std::vector<std::size_t> animation_keys_in_range(const AnimationTrack& track,
                                                 const AnimationRange& range) {
    const std::vector<VoxelAnimationKey> keys = bridge_keys(track);
    const VoxelAnimationRange raw{range.from, range.to, range.low, range.high,
                                  range.wrapped ? 1U : 0U};
    std::vector<std::uint64_t> found(voxel_animation_keys_in_range(
        keys.data(), keys.size(), &raw, nullptr, 0));
    found.resize(voxel_animation_keys_in_range(keys.data(), keys.size(), &raw,
                                               found.data(), found.size()));
    return std::vector<std::size_t>(found.begin(), found.end());
}

std::string write_animation_clip_text(const AnimationClipAsset& clip) {
    ByteWriter request;
    request.u8(static_cast<std::uint8_t>(DocumentFormat::AnimationClip));
    put_animation_clip(request, clip);
    return answer_text(document_call(DocumentOp::WriteText, request));
}

AnimationClipAsset read_animation_clip_text(std::string_view source) {
    ByteWriter request;
    request.u8(static_cast<std::uint8_t>(DocumentFormat::AnimationClip));
    request.string(source);
    const std::vector<std::uint8_t> answer =
        document_call(DocumentOp::ReadText, request);
    ByteReader reader{answer};
    return get_animation_clip(reader);
}

AnimationClipAsset load_animation_clip(const std::filesystem::path& path) {
    ByteWriter request;
    request.u8(static_cast<std::uint8_t>(DocumentFormat::AnimationClip));
    request.string(path_text(path));
    const std::vector<std::uint8_t> answer =
        document_call(DocumentOp::Load, request);
    ByteReader reader{answer};
    return get_animation_clip(reader);
}

Guid save_animation_clip(const AnimationClipAsset& clip,
                         const std::filesystem::path& path,
                         const std::filesystem::path& backup_directory) {
    ByteWriter request;
    request.u8(static_cast<std::uint8_t>(DocumentFormat::AnimationClip));
    put_animation_clip(request, clip);
    request.string(path_text(path));
    request.string(path_text(backup_directory));
    const std::vector<std::uint8_t> answer =
        document_call(DocumentOp::Save, request);
    ByteReader reader{answer};
    return reader.guid();
}

std::vector<std::string>
validate_animation_clip(const AnimationClipAsset& clip) {
    ByteWriter request;
    request.u8(static_cast<std::uint8_t>(DocumentFormat::AnimationClip));
    put_animation_clip(request, clip);
    const std::vector<std::uint8_t> answer =
        document_call(DocumentOp::ValidateAsset, request);
    ByteReader reader{answer};
    return get_strings(reader);
}

} // namespace voxel
