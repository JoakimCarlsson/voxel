#include "assets/file_io.hpp"
#include "assets/json.hpp"
#include "assets/property_json.hpp"

#include <algorithm>
#include <cmath>
#include <numbers>
#include <optional>
#include <stdexcept>
#include <string>
#include <utility>
#include <voxel/animation_clip.hpp>
#include <voxel/asset_meta.hpp>

namespace voxel {
namespace {

constexpr const char* animation_clip_format = "voxel.animation";

/**
 * @brief Checks that a document is a supported voxel.animation clip.
 * @param document Parsed clip document.
 * @throws std::runtime_error When the format name or version does not match.
 */
void expect_format(const json::Value& document) {
    const std::string found = document.string_or("format", {});
    if (found != animation_clip_format) {
        throw std::runtime_error{"not a voxel.animation clip (found \"" +
                                 found + "\")"};
    }
    const auto version =
        static_cast<std::uint32_t>(document.number_or("format_version", 0));
    if (version != animation_clip_format_version) {
        throw std::runtime_error{
            "voxel.animation format version " + std::to_string(version) +
            " is not supported; version " +
            std::to_string(animation_clip_format_version) + " is required"};
    }
}

/**
 * @brief Finds the first key strictly after a time.
 * @param track Track whose keys are sorted by time.
 * @param time Time in seconds.
 * @return Index of the first key later than time, or the key count if none.
 */
[[nodiscard]] std::size_t upper_key(const AnimationTrack& track,
                                    float time) noexcept {
    std::size_t index = 0;
    while (index < track.keys.size() && track.keys[index].time <= time) {
        ++index;
    }
    return index;
}

/** The pair of keys surrounding a sample time and the eased blend between them.
 */
struct KeySpan {
    std::size_t before{};
    std::size_t after{};
    float blend{};
};

/**
 * @brief Evaluates the ease-in form of a transition curve.
 * @param transition Curve family.
 * @param t Normalised time in [0, 1].
 * @return Eased value.
 */
[[nodiscard]] float ease_in_curve(AnimationTransition transition,
                                  float t) noexcept {
    switch (transition) {
    case AnimationTransition::Sine:
        return 1.0F - std::cos(t * std::numbers::pi_v<float> * 0.5F);
    case AnimationTransition::Quad:
        return t * t;
    case AnimationTransition::Cubic:
        return t * t * t;
    case AnimationTransition::Expo:
        return t <= 0.0F ? 0.0F : std::pow(2.0F, 10.0F * (t - 1.0F));
    case AnimationTransition::Circ:
        return 1.0F - std::sqrt(std::max(1.0F - (t * t), 0.0F));
    case AnimationTransition::Back: {
        constexpr float overshoot = 1.70158F;
        return t * t * (((overshoot + 1.0F) * t) - overshoot);
    }
    case AnimationTransition::Linear:
        break;
    }
    return t;
}

/**
 * @brief Evaluates the ease-out form of a transition curve as the mirror of
 * ease-in.
 * @param transition Curve family.
 * @param t Normalised time in [0, 1].
 * @return Eased value.
 */
[[nodiscard]] float ease_out_curve(AnimationTransition transition,
                                   float t) noexcept {
    return 1.0F - ease_in_curve(transition, 1.0F - t);
}

/**
 * @brief Flips a quaternion onto the same hemisphere as a reference.
 * @param reference Quaternion to align against.
 * @param value Quaternion to align.
 * @return value, negated when its dot with reference is negative.
 */
[[nodiscard]] Quat aligned(Quat reference, Quat value) noexcept {
    if (dot(reference, value) < 0.0F) {
        return Quat{-value.x, -value.y, -value.z, -value.w};
    }
    return value;
}

/**
 * @brief Evaluates a Catmull-Rom spline segment for one component.
 * @param before Control value preceding start.
 * @param start Value at t = 0.
 * @param end Value at t = 1.
 * @param after Control value following end.
 * @param t Normalised position in the segment.
 * @return Interpolated value.
 */
[[nodiscard]] float catmull_rom(float before, float start, float end,
                                float after, float t) noexcept {
    const float t2 = t * t;
    const float t3 = t2 * t;
    return 0.5F *
           (((2.0F * start) + ((end - before) * t) +
             (((2.0F * before) - (5.0F * start) + (4.0F * end) - after) * t2) +
             ((-before + (3.0F * start) - (3.0F * end) + after) * t3)));
}

/**
 * @brief Steps from a key index to a neighbouring key, clamped to the track.
 * @param track Track holding the keys.
 * @param index Starting key index.
 * @param step Signed offset.
 * @return Clamped index of the neighbouring key.
 */
[[nodiscard]] std::size_t neighbour(const AnimationTrack& track,
                                    std::size_t index, int step) noexcept {
    const auto count = static_cast<std::ptrdiff_t>(track.keys.size());
    const auto wanted = static_cast<std::ptrdiff_t>(index) + step;
    return static_cast<std::size_t>(
        std::clamp<std::ptrdiff_t>(wanted, 0, count > 0 ? count - 1 : 0));
}

/**
 * @brief Locates the keys surrounding a time and the eased blend between them.
 * @param track Track to sample.
 * @param time Time in seconds.
 * @return The span, or nullopt when the track has no keys. Times outside the
 * keys clamp to the first or last key.
 */
[[nodiscard]] std::optional<KeySpan> span_at(const AnimationTrack& track,
                                             float time) noexcept {
    if (track.keys.empty()) {
        return std::nullopt;
    }
    const std::size_t next = upper_key(track, time);
    if (next == 0) {
        return KeySpan{0, 0, 0.0F};
    }
    if (next >= track.keys.size()) {
        const std::size_t last = track.keys.size() - 1;
        return KeySpan{last, last, 0.0F};
    }
    const float start = track.keys[next - 1].time;
    const float end = track.keys[next].time;
    const float width = end - start;
    const float blend = width > 0.0F ? (time - start) / width : 0.0F;
    return KeySpan{next - 1, next,
                   animation_ease_curve(std::clamp(blend, 0.0F, 1.0F),
                                        track.keys[next - 1].easing)};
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
    const float t = std::clamp(blend, 0.0F, 1.0F);
    if (easing.transition == AnimationTransition::Linear) {
        return t;
    }
    switch (easing.ease) {
    case AnimationEase::In:
        return ease_in_curve(easing.transition, t);
    case AnimationEase::Out:
        return ease_out_curve(easing.transition, t);
    case AnimationEase::InOut:
        return t < 0.5F
                   ? ease_in_curve(easing.transition, t * 2.0F) * 0.5F
                   : 0.5F +
                         (ease_out_curve(easing.transition, (t * 2.0F) - 1.0F) *
                          0.5F);
    case AnimationEase::OutIn:
        break;
    }
    return t < 0.5F
               ? ease_out_curve(easing.transition, t * 2.0F) * 0.5F
               : 0.5F + (ease_in_curve(easing.transition, (t * 2.0F) - 1.0F) *
                         0.5F);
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
    const std::optional<KeySpan> span = span_at(track, time);
    if (!span.has_value()) {
        return fallback;
    }
    const Vec3 before = track.keys[span->before].vector;
    if (track.interpolation == AnimationInterpolation::Nearest ||
        span->before == span->after) {
        return before;
    }
    const Vec3 after = track.keys[span->after].vector;
    if (track.interpolation == AnimationInterpolation::Cubic) {
        const Vec3 earlier =
            track.keys[neighbour(track, span->before, -1)].vector;
        const Vec3 later = track.keys[neighbour(track, span->after, 1)].vector;
        return Vec3{
            catmull_rom(earlier.x, before.x, after.x, later.x, span->blend),
            catmull_rom(earlier.y, before.y, after.y, later.y, span->blend),
            catmull_rom(earlier.z, before.z, after.z, later.z, span->blend)};
    }
    return lerp(before, after, span->blend);
}

Quat sample_animation_rotation(const AnimationTrack& track, float time,
                               Quat fallback) noexcept {
    const std::optional<KeySpan> span = span_at(track, time);
    if (!span.has_value()) {
        return fallback;
    }
    const Quat before = track.keys[span->before].rotation;
    if (track.interpolation == AnimationInterpolation::Nearest ||
        span->before == span->after) {
        return before;
    }
    const Quat after = aligned(before, track.keys[span->after].rotation);
    if (track.interpolation == AnimationInterpolation::Cubic) {
        const Quat earlier = aligned(
            before, track.keys[neighbour(track, span->before, -1)].rotation);
        const Quat later = aligned(
            after, track.keys[neighbour(track, span->after, 1)].rotation);
        return normalize(Quat{
            catmull_rom(earlier.x, before.x, after.x, later.x, span->blend),
            catmull_rom(earlier.y, before.y, after.y, later.y, span->blend),
            catmull_rom(earlier.z, before.z, after.z, later.z, span->blend),
            catmull_rom(earlier.w, before.w, after.w, later.w, span->blend)});
    }
    return slerp(before, after, span->blend);
}

bool sample_animation_flag(const AnimationTrack& track, float time,
                           bool fallback) noexcept {
    const std::optional<KeySpan> span = span_at(track, time);
    if (!span.has_value()) {
        return fallback;
    }
    return track.keys[span->before].flag;
}

std::vector<std::size_t> animation_keys_in_range(const AnimationTrack& track,
                                                 const AnimationRange& range) {
    std::vector<std::size_t> found;
    const auto forward = [&](float from, float to) {
        for (std::size_t index = 0; index < track.keys.size(); ++index) {
            const float at = track.keys[index].time;
            if (at > from && at <= to) {
                found.push_back(index);
            }
        }
    };
    const auto backward = [&](float from, float to) {
        for (std::size_t index = track.keys.size(); index > 0; --index) {
            const float at = track.keys[index - 1].time;
            if (at < from && at >= to) {
                found.push_back(index - 1);
            }
        }
    };
    if (!range.wrapped) {
        if (range.to >= range.from) {
            forward(range.from, range.to);
        } else {
            backward(range.from, range.to);
        }
        return found;
    }
    if (range.to < range.from) {
        forward(range.from, range.high);
        forward(range.low - 1.0F, range.to);
        return found;
    }
    backward(range.from, range.low);
    backward(range.high + 1.0F, range.to);
    return found;
}

std::string write_animation_clip_text(const AnimationClipAsset& clip) {
    json::Value tracks = json::Value::array();
    for (const AnimationTrack& track : clip.tracks) {
        json::Value keys = json::Value::array();
        for (const AnimationKey& key : track.keys) {
            json::Value row = json::Value::object();
            row.set("time", json::Value::number(key.time));
            switch (track.kind) {
            case AnimationTrackKind::Position:
            case AnimationTrackKind::Scale:
                row.set("value", write_vec3(key.vector));
                break;
            case AnimationTrackKind::Rotation:
                row.set("value", write_quat(key.rotation));
                break;
            case AnimationTrackKind::Active:
                row.set("value", json::Value::boolean(key.flag));
                break;
            case AnimationTrackKind::Event:
                row.set("event", json::Value::text(key.event));
                break;
            }
            if (key.easing != AnimationEasing{}) {
                row.set("transition",
                        json::Value::text(std::string{
                            animation_transition_key(key.easing.transition)}));
                row.set("ease", json::Value::text(std::string{
                                    animation_ease_key(key.easing.ease)}));
            }
            keys.push(std::move(row));
        }
        json::Value row = json::Value::object();
        row.set("kind", json::Value::text(
                            std::string{animation_track_kind_key(track.kind)}));
        row.set("target", json::Value::text(track.target));
        row.set("interpolation",
                json::Value::text(std::string{
                    animation_interpolation_key(track.interpolation)}));
        row.set("enabled", json::Value::boolean(track.enabled));
        row.set("keys", std::move(keys));
        tracks.push(std::move(row));
    }
    json::Value document = json::Value::object();
    document.set("format", json::Value::text(animation_clip_format));
    document.set("format_version",
                 json::Value::number(animation_clip_format_version));
    document.set("name", json::Value::text(clip.name));
    document.set("duration_seconds",
                 json::Value::number(clip.duration_seconds));
    document.set("loop", json::Value::text(
                             std::string{animation_loop_mode_key(clip.loop)}));
    document.set("step_seconds", json::Value::number(clip.step_seconds));
    json::Value markers = json::Value::array();
    for (const AnimationMarker& marker : clip.markers) {
        json::Value row = json::Value::object();
        row.set("name", json::Value::text(marker.name));
        row.set("time", json::Value::number(marker.time));
        markers.push(std::move(row));
    }
    document.set("markers", std::move(markers));
    document.set("tracks", std::move(tracks));
    return json::write(document);
}

AnimationClipAsset read_animation_clip_text(std::string_view source) {
    const json::Value document = json::parse(source);
    expect_format(document);
    AnimationClipAsset clip;
    clip.name = document.string_or("name", {});
    clip.duration_seconds =
        static_cast<float>(document.number_or("duration_seconds", 1.0));
    clip.loop =
        animation_loop_mode_from_key(document.string_or("loop", "none"));
    clip.step_seconds = static_cast<float>(document.number_or(
        "step_seconds", static_cast<double>(animation_default_step_seconds)));
    const json::Value* markers = document.find("markers");
    if (markers != nullptr && markers->is(json::Kind::Array)) {
        for (const json::Value& row : markers->items()) {
            clip.markers.push_back(AnimationMarker{
                row.string_or("name", {}),
                static_cast<float>(row.number_or("time", 0.0))});
        }
        sort_animation_markers(clip);
    }
    const json::Value* tracks = document.find("tracks");
    if (tracks == nullptr || !tracks->is(json::Kind::Array)) {
        return clip;
    }
    for (const json::Value& row : tracks->items()) {
        AnimationTrack track;
        track.kind =
            animation_track_kind_from_key(row.string_or("kind", "position"));
        track.target = row.string_or("target", {});
        track.interpolation = animation_interpolation_from_key(
            row.string_or("interpolation", "linear"));
        track.enabled = row.bool_or("enabled", true);
        const json::Value* keys = row.find("keys");
        if (keys != nullptr && keys->is(json::Kind::Array)) {
            for (const json::Value& entry : keys->items()) {
                AnimationKey key;
                key.time = static_cast<float>(entry.number_or("time", 0.0));
                switch (track.kind) {
                case AnimationTrackKind::Position:
                case AnimationTrackKind::Scale:
                    key.vector = read_vec3(entry.find("value"));
                    break;
                case AnimationTrackKind::Rotation:
                    key.rotation = read_quat(entry.find("value"));
                    break;
                case AnimationTrackKind::Active:
                    key.flag = entry.bool_or("value", true);
                    break;
                case AnimationTrackKind::Event:
                    key.event = entry.string_or("event", {});
                    break;
                }
                key.easing.transition = animation_transition_from_key(
                    entry.string_or("transition", "linear"));
                key.easing.ease =
                    animation_ease_from_key(entry.string_or("ease", "in_out"));
                track.keys.push_back(std::move(key));
            }
        }
        sort_animation_keys(track);
        clip.tracks.push_back(std::move(track));
    }
    return clip;
}

AnimationClipAsset load_animation_clip(const std::filesystem::path& path) {
    AnimationClipAsset clip = read_animation_clip_text(read_text_file(path));
    const std::optional<AssetMeta> meta = load_asset_meta(path);
    clip.id = meta.has_value() ? meta->id : Guid{};
    if (clip.name.empty()) {
        clip.name = path.stem().string();
    }
    return clip;
}

Guid save_animation_clip(const AnimationClipAsset& clip,
                         const std::filesystem::path& path,
                         const std::filesystem::path& backup_directory) {
    replace_text_file(path, write_animation_clip_text(clip), backup_directory);
    if (clip.id.valid()) {
        save_asset_meta(path, AssetMeta{clip.id});
        return clip.id;
    }
    return ensure_asset_meta(path).id;
}

std::vector<std::string>
validate_animation_clip(const AnimationClipAsset& clip) {
    std::vector<std::string> problems;
    if (clip.name.empty()) {
        problems.emplace_back("the clip has no name");
    }
    if (clip.duration_seconds <= 0.0F) {
        problems.emplace_back("the clip duration is not positive");
    }
    if (clip.step_seconds <= 0.0F) {
        problems.emplace_back("the clip step is not positive");
    }
    if (clip.tracks.empty()) {
        problems.emplace_back("the clip has no tracks");
    }
    for (std::size_t index = 0; index < clip.markers.size(); ++index) {
        const AnimationMarker& marker = clip.markers[index];
        if (marker.name.empty()) {
            problems.emplace_back("a marker has no name");
        }
        if (marker.time < 0.0F || marker.time > clip.duration_seconds) {
            problems.push_back("marker " + marker.name +
                               " is outside the duration");
        }
        for (std::size_t other = index + 1; other < clip.markers.size();
             ++other) {
            if (clip.markers[other].name == marker.name) {
                problems.push_back("marker " + marker.name + " is named twice");
                break;
            }
        }
    }
    for (std::size_t index = 0; index < clip.tracks.size(); ++index) {
        const AnimationTrack& track = clip.tracks[index];
        const std::string where = "track " + std::to_string(index);
        if (track.keys.empty()) {
            problems.push_back(where + " has no keys");
        }
        for (const AnimationKey& key : track.keys) {
            if (key.time < 0.0F || key.time > clip.duration_seconds) {
                problems.push_back(where + " has a key outside the duration");
                break;
            }
        }
        if (track.kind == AnimationTrackKind::Scale) {
            for (const AnimationKey& key : track.keys) {
                if (key.vector.x == 0.0F || key.vector.y == 0.0F ||
                    key.vector.z == 0.0F) {
                    problems.push_back(where + " has a zero scale key");
                    break;
                }
            }
        }
        if (track.kind == AnimationTrackKind::Event) {
            for (const AnimationKey& key : track.keys) {
                if (key.event.empty()) {
                    problems.push_back(where + " has an unnamed event key");
                    break;
                }
            }
        }
        for (std::size_t other = index + 1; other < clip.tracks.size();
             ++other) {
            if (clip.tracks[other].kind == track.kind &&
                clip.tracks[other].target == track.target &&
                track.kind != AnimationTrackKind::Event) {
                problems.push_back(where + " duplicates track " +
                                   std::to_string(other));
                break;
            }
        }
    }
    return problems;
}

} // namespace voxel
