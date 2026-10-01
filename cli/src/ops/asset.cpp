#include "ops/describe.hpp"
#include "ops/ops.hpp"

#include <algorithm>
#include <system_error>
#include <utility>
#include <voxel/animation_clip.hpp>
#include <voxel/audio_clip.hpp>
#include <voxel/audio_resource.hpp>
#include <voxel/project_tree.hpp>

namespace voxel::cli {
namespace {

/**
 * @brief Returns the name of an entry kind.
 * @param kind The kind.
 */
[[nodiscard]] std::string kind_key(EntryKind kind) {
    switch (kind) {
    case EntryKind::Folder:
        return "folder";
    case EntryKind::Vox:
        return "vox";
    case EntryKind::Scene:
        return "scene";
    case EntryKind::Prefab:
        return "prefab";
    case EntryKind::Ui:
        return "ui";
    case EntryKind::Audio:
        return "audio";
    case EntryKind::AudioResource:
        return "audio_resource";
    case EntryKind::Animation:
        return "animation";
    case EntryKind::Particles:
        return "particles";
    case EntryKind::Source:
        return "source";
    case EntryKind::Text:
        return "text";
    case EntryKind::Other:
        break;
    }
    return "other";
}

/**
 * @brief Searches text for a substring, ignoring case.
 * @param text The text to search.
 * @param needle The substring; an empty one always matches.
 */
[[nodiscard]] bool contains(std::string_view text, std::string_view needle) {
    if (needle.empty()) {
        return true;
    }
    const auto found =
        std::ranges::search(text, needle, [](char left, char right) {
            return std::tolower(static_cast<unsigned char>(left)) ==
                   std::tolower(static_cast<unsigned char>(right));
        });
    return !found.empty();
}

/**
 * @brief Adds an audio clip's format and measured properties, or the error.
 * @param out The object to fill.
 * @param absolute The clip file.
 */
void describe_audio_clip(Value& out, const std::filesystem::path& absolute) {
    out.set("audio_format",
            std::string{audio_format_key(audio_format_of(absolute))});
    try {
        const AudioClip clip = load_audio_clip(absolute);
        out.set("channels", static_cast<std::int64_t>(clip.channels()));
        out.set("sample_rate", static_cast<std::int64_t>(clip.sample_rate()));
        out.set("frames", static_cast<std::int64_t>(clip.frames().value));
        out.set("duration_seconds", clip.info().duration_seconds());
        out.set("streaming",
                std::string{audio_stream_policy_key(resolved_stream_policy(
                    AudioStreamPolicy::Automatic, clip.info()))});
    } catch (const std::exception& problem) {
        out.set("error", std::string{problem.what()});
    }
}

/**
 * @brief Adds an animation clip's name, duration, tracks and validation
 * problems, or the error.
 * @param out The object to fill.
 * @param absolute The clip file.
 */
void describe_animation_clip(Value& out,
                             const std::filesystem::path& absolute) {
    try {
        const AnimationClipAsset clip = load_animation_clip(absolute);
        out.set("name", clip.name);
        out.set("duration_seconds", static_cast<double>(clip.duration_seconds));
        out.set("loop", std::string{animation_loop_mode_key(clip.loop)});
        Value tracks = Value::array();
        for (const AnimationTrack& track : clip.tracks) {
            Value row = Value::object();
            row.set("kind", std::string{animation_track_kind_key(track.kind)});
            row.set("target", track.target);
            row.set("keys", static_cast<std::int64_t>(track.keys.size()));
            tracks.push(std::move(row));
        }
        out.set("tracks", std::move(tracks));
        Value problems = Value::array();
        for (const std::string& problem : validate_animation_clip(clip)) {
            problems.push(Value::text(problem));
        }
        out.set("problems", std::move(problems));
    } catch (const std::exception& problem) {
        out.set("error", std::string{problem.what()});
    }
}

/**
 * @brief Adds an audio resource's selection settings, entries and validation
 * problems, or the error.
 * @param out The object to fill.
 * @param context The command context, used to resolve clip paths.
 * @param absolute The resource file.
 */
void describe_audio_resource(Value& out, Context& context,
                             const std::filesystem::path& absolute) {
    try {
        const AudioResourceAsset asset = load_audio_resource(absolute);
        out.set("mode", std::string{audio_selection_mode_key(asset.mode)});
        out.set("avoid_recent", static_cast<std::int64_t>(asset.avoid_recent));
        out.set("gain_minimum", static_cast<double>(asset.gain.minimum));
        out.set("gain_maximum", static_cast<double>(asset.gain.maximum));
        out.set("pitch_minimum", static_cast<double>(asset.pitch.minimum));
        out.set("pitch_maximum", static_cast<double>(asset.pitch.maximum));
        Value entries = Value::array();
        for (const AudioResourceEntry& entry : asset.entries) {
            const std::string path =
                entry.clip.asset.valid()
                    ? context.assets().index().path_for(entry.clip.asset)
                    : std::string{};
            Value row = Value::object();
            row.set("entry", to_string(entry.id));
            row.set("clip", path.empty() ? entry.clip.last_known_path : path);
            row.set("weight", static_cast<double>(entry.weight));
            row.set("gain", static_cast<double>(entry.gain));
            row.set("missing", path.empty());
            entries.push(std::move(row));
        }
        out.set("entries", std::move(entries));
        Value problems = Value::array();
        for (const std::string& problem : validate_audio_resource(asset)) {
            problems.push(Value::text(problem));
        }
        out.set("problems", std::move(problems));
    } catch (const std::exception& problem) {
        out.set("error", std::string{problem.what()});
    }
}

/**
 * @brief The substring and kind that asset rows must match; empty values match
 * all.
 */
struct AssetFilter {
    std::string needle;
    std::string kind;
};

/**
 * @brief Lists the project's assets that match a filter.
 * @param context The command context.
 * @param filter The filter.
 * @return An array of rows with path, asset and kind.
 */
[[nodiscard]] Value asset_rows(Context& context, const AssetFilter& filter) {
    Value out = Value::array();
    for (const AssetIndexEntry& entry : context.assets().index().entries()) {
        if (!contains(entry.relative, filter.needle)) {
            continue;
        }
        const std::string entry_kind =
            kind_key(entry_kind_of(std::filesystem::path{entry.relative}));
        if (!filter.kind.empty() && entry_kind != filter.kind) {
            continue;
        }
        Value row = Value::object();
        row.set("path", entry.relative);
        row.set("asset", to_string(entry.id));
        row.set("kind", entry_kind);
        out.push(std::move(row));
    }
    return out;
}

} // namespace

OpResult asset_list(Context& context, const Invocation& call) {
    return rows(
        asset_rows(context, AssetFilter{{}, call.option_or("kind", {})}));
}

OpResult asset_find(Context& context, const Invocation& call) {
    return rows(asset_rows(context, AssetFilter{std::string{call.argument(0)},
                                                call.option_or("kind", {})}));
}

OpResult asset_show(Context& context, const Invocation& call) {
    const std::string_view wanted = call.argument(0);
    AssetIndex& index = context.assets().index();
    std::string relative{wanted};
    const std::optional<Guid> identity = guid_from_string(wanted);
    if (identity.has_value()) {
        relative = index.path_for(*identity);
    }
    const Guid asset = identity.value_or(index.id_for(relative));
    if (relative.empty() || !asset.valid()) {
        std::string message = "No asset in this project is ";
        message += wanted;
        return failed(ExitCode::Usage, "unknown_asset", std::move(message),
                      std::string{wanted}, {});
    }
    const std::filesystem::path absolute = context.absolute(relative);
    std::error_code problem;
    Value out = Value::object();
    out.set("path", relative);
    out.set("asset", to_string(asset));
    out.set("kind", kind_key(entry_kind_of(absolute)));
    out.set("absolute", absolute.generic_string());
    out.set("exists", std::filesystem::exists(absolute, problem));
    out.set("meta", asset_meta_path(absolute).generic_string());
    out.set("has_meta",
            std::filesystem::exists(asset_meta_path(absolute), problem));
    if (std::filesystem::is_regular_file(absolute, problem)) {
        out.set("size", static_cast<std::int64_t>(
                            std::filesystem::file_size(absolute, problem)));
    }
    const EntryKind kind = entry_kind_of(absolute);
    if (kind == EntryKind::Audio) {
        describe_audio_clip(out, absolute);
    } else if (kind == EntryKind::AudioResource) {
        describe_audio_resource(out, context, absolute);
    } else if (kind == EntryKind::Animation) {
        describe_animation_clip(out, absolute);
    }
    return fields(std::move(out));
}

} // namespace voxel::cli
