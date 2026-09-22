#include "command/workspace.hpp"
#include "ops/describe.hpp"
#include "ops/ops.hpp"

#include <charconv>
#include <cstdlib>
#include <filesystem>
#include <optional>
#include <string>
#include <system_error>
#include <utility>
#include <vector>
#include <voxel/animation_clip.hpp>
#include <voxel/asset_meta.hpp>
#include <voxel/project.hpp>
#include <voxel/project_tree.hpp>

namespace voxel::cli {
namespace {

struct OpenClip {
    std::string relative;
    std::filesystem::path absolute;
    AnimationClipAsset clip;
};

[[nodiscard]] std::optional<Failure>
open_clip(Context& context, std::string_view wanted, OpenClip& open) {
    AssetIndex& index = context.assets().index();
    std::string relative{wanted};
    const std::optional<Guid> identity = guid_from_string(wanted);
    if (identity.has_value()) {
        relative = index.path_for(*identity);
    }
    if (relative.empty()) {
        return Failure{ExitCode::Usage,
                       "unknown_asset",
                       "No asset in this project is " + std::string{wanted},
                       std::string{wanted},
                       {}};
    }
    const std::filesystem::path absolute = context.absolute(relative);
    std::error_code problem;
    if (!std::filesystem::exists(absolute, problem)) {
        return Failure{ExitCode::Usage,
                       "no_such_asset",
                       relative + " does not exist",
                       relative,
                       {}};
    }
    if (entry_kind_of(absolute) != EntryKind::Animation) {
        return Failure{ExitCode::Usage,
                       "not_an_animation",
                       relative + " is not an animation clip",
                       relative,
                       {}};
    }
    try {
        open.clip = load_animation_clip(absolute);
    } catch (const std::exception& failure) {
        return Failure{ExitCode::Document,
                       "unreadable_clip",
                       std::string{failure.what()},
                       relative,
                       {}};
    }
    open.relative = relative;
    open.absolute = absolute;
    return std::nullopt;
}

[[nodiscard]] std::optional<Failure> write_clip(Context& context,
                                                const OpenClip& open) {
    ensure_project_state_directory(context.root());
    try {
        static_cast<void>(save_animation_clip(open.clip, open.absolute,
                                              context.state_directory()));
    } catch (const std::exception& failure) {
        return Failure{ExitCode::Operation,
                       "write_failed",
                       std::string{failure.what()},
                       open.relative,
                       {}};
    }
    context.assets().forget(open.relative);
    context.assets().index().scan();
    return std::nullopt;
}

[[nodiscard]] bool read_index(std::string_view text, std::size_t count,
                              std::size_t& index) {
    std::size_t parsed = 0;
    const auto* first = text.data();
    const auto result = std::from_chars(first, first + text.size(), parsed);
    if (result.ec != std::errc{} || parsed >= count) {
        return false;
    }
    index = parsed;
    return true;
}

[[nodiscard]] bool read_seconds(std::string_view text, float& seconds) {
    const std::string copy{text};
    char* end = nullptr;
    const float parsed = std::strtof(copy.c_str(), &end);
    if (end == copy.c_str() || *end != '\0') {
        return false;
    }
    seconds = parsed;
    return true;
}

[[nodiscard]] Value key_row(const AnimationTrack& track,
                            const AnimationKey& key) {
    Value row = Value::object();
    row.set("time", static_cast<double>(key.time));
    switch (track.kind) {
    case AnimationTrackKind::Position:
    case AnimationTrackKind::Scale:
        row.set("value", from_vec3(key.vector));
        break;
    case AnimationTrackKind::Rotation:
        row.set("value", from_property(make_rotation(key.rotation)));
        break;
    case AnimationTrackKind::Active:
        row.set("value", key.flag);
        break;
    case AnimationTrackKind::Event:
        row.set("value", key.event);
        break;
    }
    row.set("transition",
            std::string{animation_transition_key(key.easing.transition)});
    row.set("ease", std::string{animation_ease_key(key.easing.ease)});
    return row;
}

[[nodiscard]] Value track_row(const AnimationTrack& track, std::size_t index) {
    Value row = Value::object();
    row.set("track", static_cast<std::int64_t>(index));
    row.set("kind", std::string{animation_track_kind_key(track.kind)});
    row.set("target", track.target);
    row.set("interpolation",
            std::string{animation_interpolation_key(track.interpolation)});
    row.set("enabled", track.enabled);
    row.set("keys", static_cast<std::int64_t>(track.keys.size()));
    Value keys = Value::array();
    for (const AnimationKey& key : track.keys) {
        keys.push(key_row(track, key));
    }
    row.set("key_list", std::move(keys));
    return row;
}

[[nodiscard]] Value clip_fields(const AnimationClipAsset& clip) {
    Value out = Value::object();
    out.set("name", clip.name);
    out.set("duration_seconds", static_cast<double>(clip.duration_seconds));
    out.set("loop", std::string{animation_loop_mode_key(clip.loop)});
    out.set("step_seconds", static_cast<double>(clip.step_seconds));
    Value markers = Value::array();
    for (const AnimationMarker& marker : clip.markers) {
        Value row = Value::object();
        row.set("name", marker.name);
        row.set("time", static_cast<double>(marker.time));
        markers.push(std::move(row));
    }
    out.set("markers", std::move(markers));
    Value tracks = Value::array();
    for (std::size_t index = 0; index < clip.tracks.size(); ++index) {
        tracks.push(track_row(clip.tracks[index], index));
    }
    out.set("tracks", std::move(tracks));
    return out;
}

[[nodiscard]] bool read_key_value(const AnimationTrack& track,
                                  std::string_view text, AnimationKey& key) {
    switch (track.kind) {
    case AnimationTrackKind::Position:
    case AnimationTrackKind::Scale:
        return read_vector(text, key.vector);
    case AnimationTrackKind::Rotation: {
        Vec3 axis{};
        const std::size_t split = text.rfind(',');
        if (split == std::string_view::npos ||
            !read_vector(text.substr(0, split), axis)) {
            return false;
        }
        float angle = 0.0F;
        if (!read_seconds(text.substr(split + 1), angle)) {
            return false;
        }
        key.rotation =
            length(axis) > 0.0F
                ? quat_from_axis_angle(normalize(axis), radians(angle))
                : Quat{};
        return true;
    }
    case AnimationTrackKind::Active:
        key.flag = text == "true" || text == "1";
        return key.flag || text == "false" || text == "0";
    case AnimationTrackKind::Event:
        key.event = std::string{text};
        return !key.event.empty();
    }
    return false;
}

} // namespace

OpResult animation_new(Context& context, const Invocation& call) {
    const std::string relative{call.argument(0)};
    const std::filesystem::path path = context.absolute(relative);
    std::error_code problem;
    if (std::filesystem::exists(path, problem)) {
        return failed(ExitCode::Usage, "already_exists",
                      relative + " already exists", relative, {});
    }
    AnimationClipAsset clip;
    clip.name = call.option_or("name", path.stem().string());
    if (const std::string* duration = call.option("duration");
        duration != nullptr &&
        !read_seconds(*duration, clip.duration_seconds)) {
        return failed(ExitCode::Usage, "bad_duration",
                      "Could not read the duration " + *duration, relative,
                      "duration");
    }
    clip.loop = animation_loop_mode_from_key(call.option_or("loop", "none"));
    Value out = clip_fields(clip);
    out.set("path", relative);
    if (context.options().dry_run) {
        return dry_run(std::move(out), "New Animation");
    }
    std::filesystem::create_directories(path.parent_path(), problem);
    const ProjectResult made =
        create_document_asset(path, DocumentAssetKind::Animation);
    if (!made.ok) {
        return failed(ExitCode::Operation, "create_failed", made.message,
                      relative, {});
    }
    OpenClip open{relative, path, clip};
    open.clip.id = context.assets().index().id_for(relative);
    if (const std::optional<Failure> failure = write_clip(context, open);
        failure.has_value()) {
        return OpResult{Shape::Fields, {}, {}, failure};
    }
    out.set("asset", to_string(context.assets().index().id_for(relative)));
    out.set("command", "New Animation");
    return fields(std::move(out));
}

OpResult animation_show(Context& context, const Invocation& call) {
    OpenClip open;
    if (const std::optional<Failure> failure =
            open_clip(context, call.argument(0), open);
        failure.has_value()) {
        return OpResult{Shape::Fields, {}, {}, failure};
    }
    Value out = clip_fields(open.clip);
    out.set("path", open.relative);
    out.set("asset", to_string(open.clip.id));
    Value problems = Value::array();
    for (const std::string& problem : validate_animation_clip(open.clip)) {
        problems.push(Value::text(problem));
    }
    out.set("problems", std::move(problems));
    return fields(std::move(out));
}

OpResult animation_set(Context& context, const Invocation& call) {
    OpenClip open;
    if (const std::optional<Failure> failure =
            open_clip(context, call.argument(0), open);
        failure.has_value()) {
        return OpResult{Shape::Fields, {}, {}, failure};
    }
    if (const std::string* name = call.option("name"); name != nullptr) {
        open.clip.name = *name;
    }
    if (const std::string* duration = call.option("duration");
        duration != nullptr &&
        !read_seconds(*duration, open.clip.duration_seconds)) {
        return failed(ExitCode::Usage, "bad_duration",
                      "Could not read the duration " + *duration, open.relative,
                      "duration");
    }
    if (const std::string* loop = call.option("loop"); loop != nullptr) {
        open.clip.loop = animation_loop_mode_from_key(*loop);
    }
    if (const std::string* step = call.option("step");
        step != nullptr && !read_seconds(*step, open.clip.step_seconds)) {
        return failed(ExitCode::Usage, "bad_step",
                      "Could not read the step " + *step, open.relative,
                      "step");
    }
    Value out = clip_fields(open.clip);
    out.set("path", open.relative);
    if (context.options().dry_run) {
        return dry_run(std::move(out), "Set Animation");
    }
    if (const std::optional<Failure> failure = write_clip(context, open);
        failure.has_value()) {
        return OpResult{Shape::Fields, {}, {}, failure};
    }
    out.set("command", "Set Animation");
    return fields(std::move(out));
}

OpResult animation_track_add(Context& context, const Invocation& call) {
    OpenClip open;
    if (const std::optional<Failure> failure =
            open_clip(context, call.argument(0), open);
        failure.has_value()) {
        return OpResult{Shape::Fields, {}, {}, failure};
    }
    AnimationTrack track;
    track.kind = animation_track_kind_from_key(call.argument(1));
    track.target = call.option_or("target", std::string{});
    track.interpolation = animation_interpolation_from_key(
        call.option_or("interpolation", "linear"));
    open.clip.tracks.push_back(std::move(track));
    Value out = Value::object();
    out.set("path", open.relative);
    out.set("track", static_cast<std::int64_t>(open.clip.tracks.size() - 1));
    out.set("kind", std::string{call.argument(1)});
    if (context.options().dry_run) {
        return dry_run(std::move(out), "Add Track");
    }
    if (const std::optional<Failure> failure = write_clip(context, open);
        failure.has_value()) {
        return OpResult{Shape::Fields, {}, {}, failure};
    }
    out.set("command", "Add Track");
    return fields(std::move(out));
}

OpResult animation_track_remove(Context& context, const Invocation& call) {
    OpenClip open;
    if (const std::optional<Failure> failure =
            open_clip(context, call.argument(0), open);
        failure.has_value()) {
        return OpResult{Shape::Fields, {}, {}, failure};
    }
    std::size_t index = 0;
    if (!read_index(call.argument(1), open.clip.tracks.size(), index)) {
        return failed(ExitCode::Usage, "unknown_track",
                      "No track " + std::string{call.argument(1)} + " in " +
                          open.relative,
                      open.relative, {});
    }
    Value out = Value::object();
    out.set("path", open.relative);
    out.set("track", static_cast<std::int64_t>(index));
    open.clip.tracks.erase(open.clip.tracks.begin() +
                           static_cast<std::ptrdiff_t>(index));
    if (context.options().dry_run) {
        return dry_run(std::move(out), "Remove Track");
    }
    if (const std::optional<Failure> failure = write_clip(context, open);
        failure.has_value()) {
        return OpResult{Shape::Fields, {}, {}, failure};
    }
    out.set("command", "Remove Track");
    return fields(std::move(out));
}

OpResult animation_key_set(Context& context, const Invocation& call) {
    OpenClip open;
    if (const std::optional<Failure> failure =
            open_clip(context, call.argument(0), open);
        failure.has_value()) {
        return OpResult{Shape::Fields, {}, {}, failure};
    }
    std::size_t index = 0;
    if (!read_index(call.argument(1), open.clip.tracks.size(), index)) {
        return failed(ExitCode::Usage, "unknown_track",
                      "No track " + std::string{call.argument(1)} + " in " +
                          open.relative,
                      open.relative, {});
    }
    AnimationTrack& track = open.clip.tracks[index];
    AnimationKey key;
    if (!read_seconds(call.argument(2), key.time)) {
        return failed(ExitCode::Usage, "bad_time",
                      "Could not read the time " +
                          std::string{call.argument(2)},
                      open.relative, "time");
    }
    key.easing.transition =
        animation_transition_from_key(call.option_or("transition", "linear"));
    key.easing.ease = animation_ease_from_key(call.option_or("ease", "in_out"));
    const std::string value = call.option_or("value", std::string{});
    if (!read_key_value(track, value, key)) {
        return failed(ExitCode::Usage, "bad_value",
                      "Could not read the value " + value + " for a " +
                          std::string{animation_track_kind_key(track.kind)} +
                          " track",
                      open.relative, "value");
    }
    Value out = Value::object();
    out.set("path", open.relative);
    out.set("track", static_cast<std::int64_t>(index));
    out.set("key", key_row(track, key));
    static_cast<void>(set_animation_key(track, std::move(key)));
    if (context.options().dry_run) {
        return dry_run(std::move(out), "Set Key");
    }
    if (const std::optional<Failure> failure = write_clip(context, open);
        failure.has_value()) {
        return OpResult{Shape::Fields, {}, {}, failure};
    }
    out.set("command", "Set Key");
    return fields(std::move(out));
}

OpResult animation_key_remove(Context& context, const Invocation& call) {
    OpenClip open;
    if (const std::optional<Failure> failure =
            open_clip(context, call.argument(0), open);
        failure.has_value()) {
        return OpResult{Shape::Fields, {}, {}, failure};
    }
    std::size_t index = 0;
    if (!read_index(call.argument(1), open.clip.tracks.size(), index)) {
        return failed(ExitCode::Usage, "unknown_track",
                      "No track " + std::string{call.argument(1)} + " in " +
                          open.relative,
                      open.relative, {});
    }
    float time = 0.0F;
    if (!read_seconds(call.argument(2), time)) {
        return failed(ExitCode::Usage, "bad_time",
                      "Could not read the time " +
                          std::string{call.argument(2)},
                      open.relative, "time");
    }
    if (!erase_animation_key(open.clip.tracks[index], time)) {
        return failed(ExitCode::Usage, "unknown_key",
                      "Track " + std::string{call.argument(1)} +
                          " has no key at " + std::string{call.argument(2)},
                      open.relative, "time");
    }
    Value out = Value::object();
    out.set("path", open.relative);
    out.set("track", static_cast<std::int64_t>(index));
    out.set("time", static_cast<double>(time));
    if (context.options().dry_run) {
        return dry_run(std::move(out), "Remove Key");
    }
    if (const std::optional<Failure> failure = write_clip(context, open);
        failure.has_value()) {
        return OpResult{Shape::Fields, {}, {}, failure};
    }
    out.set("command", "Remove Key");
    return fields(std::move(out));
}

OpResult animation_marker_set(Context& context, const Invocation& call) {
    OpenClip open;
    if (const std::optional<Failure> failure =
            open_clip(context, call.argument(0), open);
        failure.has_value()) {
        return OpResult{Shape::Fields, {}, {}, failure};
    }
    const std::string name{call.argument(1)};
    if (name.empty()) {
        return failed(ExitCode::Usage, "bad_marker", "A marker needs a name",
                      open.relative, "name");
    }
    float time = 0.0F;
    if (!read_seconds(call.argument(2), time)) {
        return failed(ExitCode::Usage, "bad_time",
                      "Could not read the time " +
                          std::string{call.argument(2)},
                      open.relative, "time");
    }
    set_animation_marker(open.clip, AnimationMarker{name, time});
    Value out = Value::object();
    out.set("path", open.relative);
    out.set("name", name);
    out.set("time", static_cast<double>(time));
    if (context.options().dry_run) {
        return dry_run(std::move(out), "Set Marker");
    }
    if (const std::optional<Failure> failure = write_clip(context, open);
        failure.has_value()) {
        return OpResult{Shape::Fields, {}, {}, failure};
    }
    out.set("command", "Set Marker");
    return fields(std::move(out));
}

OpResult animation_marker_remove(Context& context, const Invocation& call) {
    OpenClip open;
    if (const std::optional<Failure> failure =
            open_clip(context, call.argument(0), open);
        failure.has_value()) {
        return OpResult{Shape::Fields, {}, {}, failure};
    }
    const std::string name{call.argument(1)};
    if (!erase_animation_marker(open.clip, name)) {
        return failed(ExitCode::Usage, "unknown_marker",
                      open.relative + " has no marker " + name, open.relative,
                      "name");
    }
    Value out = Value::object();
    out.set("path", open.relative);
    out.set("name", name);
    if (context.options().dry_run) {
        return dry_run(std::move(out), "Remove Marker");
    }
    if (const std::optional<Failure> failure = write_clip(context, open);
        failure.has_value()) {
        return OpResult{Shape::Fields, {}, {}, failure};
    }
    out.set("command", "Remove Marker");
    return fields(std::move(out));
}

} // namespace voxel::cli
