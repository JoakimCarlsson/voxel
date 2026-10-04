#include "assets/file_io.hpp"
#include "assets/json.hpp"
#include "assets/property_json.hpp"
#include "audio/audio_bridge.hpp"

#include <algorithm>
#include <optional>
#include <stdexcept>
#include <utility>
#include <voxel/asset_meta.hpp>
#include <voxel/audio_resource.hpp>

namespace voxel {
namespace {

/**
 * Value of the `format` member that identifies an audio selection resource.
 */
constexpr const char* audio_resource_format = "voxel.audio";

/**
 * @brief Encodes an audio range as an object with minimum and maximum.
 * @param range Range to encode.
 * @return The object value.
 */
[[nodiscard]] json::Value write_range(const AudioRange& range) {
    json::Value result = json::Value::object();
    result.set("minimum", json::Value::number(range.minimum));
    result.set("maximum", json::Value::number(range.maximum));
    return result;
}

/**
 * @brief Decodes an audio range, defaulting absent bounds to one and ordering
 * them.
 * @param source Object value, may be null.
 * @return The range; a null value gives a default range.
 */
[[nodiscard]] AudioRange read_range(const json::Value* source) {
    AudioRange range{};
    if (source == nullptr) {
        return range;
    }
    range.minimum = static_cast<float>(source->number_or("minimum", 1.0));
    range.maximum = static_cast<float>(source->number_or("maximum", 1.0));
    if (range.maximum < range.minimum) {
        std::swap(range.minimum, range.maximum);
    }
    return range;
}

/**
 * @brief Verifies the format name and version of an audio resource document.
 * @param document Parsed document.
 * @throws std::runtime_error Naming the format or version found and the one
 * required.
 */
void expect_format(const json::Value& document) {
    const std::string found = document.string_or("format", {});
    if (found != audio_resource_format) {
        throw std::runtime_error{"not a voxel.audio resource (found \"" +
                                 found + "\")"};
    }
    const auto version =
        static_cast<std::uint32_t>(document.number_or("format_version", 0));
    if (version != audio_resource_format_version) {
        throw std::runtime_error{
            "voxel.audio format version " + std::to_string(version) +
            " is not supported; version " +
            std::to_string(audio_resource_format_version) + " is required"};
    }
}

} // namespace

std::string_view audio_selection_mode_key(AudioSelectionMode mode) noexcept {
    switch (mode) {
    case AudioSelectionMode::Sequential:
        return "sequential";
    case AudioSelectionMode::Shuffle:
        return "shuffle";
    case AudioSelectionMode::Random:
        break;
    }
    return "random";
}

AudioSelectionMode
audio_selection_mode_from_key(std::string_view key) noexcept {
    if (key == "sequential") {
        return AudioSelectionMode::Sequential;
    }
    if (key == "shuffle") {
        return AudioSelectionMode::Shuffle;
    }
    return AudioSelectionMode::Random;
}

std::string write_audio_resource_text(const AudioResourceAsset& asset) {
    json::Value entries = json::Value::array();
    for (const AudioResourceEntry& entry : asset.entries) {
        json::Value row = json::Value::object();
        row.set("id", guid_text(entry.id));
        row.set("clip", write_asset_reference(entry.clip));
        row.set("weight", json::Value::number(entry.weight));
        row.set("gain", json::Value::number(entry.gain));
        entries.push(std::move(row));
    }
    json::Value document = json::Value::object();
    document.set("format", json::Value::text(audio_resource_format));
    document.set("format_version",
                 json::Value::number(audio_resource_format_version));
    document.set("mode", json::Value::text(std::string{
                             audio_selection_mode_key(asset.mode)}));
    document.set("avoid_recent", json::Value::number(asset.avoid_recent));
    document.set("gain", write_range(asset.gain));
    document.set("pitch", write_range(asset.pitch));
    document.set("bus", json::Value::number(asset.bus.value));
    document.set("entries", std::move(entries));
    return json::write(document);
}

AudioResourceAsset read_audio_resource_text(std::string_view source) {
    const json::Value document = json::parse(source);
    expect_format(document);
    AudioResourceAsset asset;
    asset.mode =
        audio_selection_mode_from_key(document.string_or("mode", "random"));
    asset.avoid_recent =
        static_cast<std::uint32_t>(document.number_or("avoid_recent", 1.0));
    asset.gain = read_range(document.find("gain"));
    asset.pitch = read_range(document.find("pitch"));
    asset.bus =
        AudioBusId{static_cast<std::uint32_t>(document.number_or("bus", 0.0))};
    if (const json::Value* entries = document.find("entries");
        entries != nullptr && entries->is(json::Kind::Array)) {
        for (const json::Value& row : entries->items()) {
            AudioResourceEntry entry;
            entry.id = read_guid(row, "id");
            entry.clip = read_asset_reference(row.find("clip"));
            entry.weight = static_cast<float>(row.number_or("weight", 1.0));
            entry.gain = static_cast<float>(row.number_or("gain", 1.0));
            asset.entries.push_back(std::move(entry));
        }
    }
    return asset;
}

AudioResourceAsset load_audio_resource(const std::filesystem::path& path) {
    AudioResourceAsset asset = read_audio_resource_text(read_text_file(path));
    const std::optional<AssetMeta> meta = load_asset_meta(path);
    asset.id = meta.has_value() ? meta->id : Guid{};
    return asset;
}

Guid save_audio_resource(const AudioResourceAsset& asset,
                         const std::filesystem::path& path,
                         const std::filesystem::path& backup_directory) {
    replace_text_file(path, write_audio_resource_text(asset), backup_directory);
    if (asset.id.valid()) {
        save_asset_meta(path, AssetMeta{asset.id});
        return asset.id;
    }
    return ensure_asset_meta(path).id;
}

void AudioSelector::reset() noexcept {
    cursor_ = 0;
    recent_.clear();
    bag_.clear();
}

AudioSelection AudioSelector::select(const AudioResourceAsset& asset) {
    std::vector<VoxelAudioEntry> entries;
    entries.reserve(asset.entries.size());
    for (const AudioResourceEntry& entry : asset.entries) {
        entries.push_back(VoxelAudioEntry{entry.weight, entry.gain});
    }
    VoxelAudioResourceShape shape{};
    shape.mode = static_cast<std::uint32_t>(asset.mode);
    shape.avoid_recent = asset.avoid_recent;
    shape.gain_minimum = asset.gain.minimum;
    shape.gain_maximum = asset.gain.maximum;
    shape.pitch_minimum = asset.pitch.minimum;
    shape.pitch_maximum = asset.pitch.maximum;
    shape.entries = entries.data();
    shape.entry_count = entries.size();

    const std::size_t room = asset.entries.size() + 1;
    std::vector<std::uint64_t> recent(std::max(recent_.size(), room));
    std::vector<std::uint64_t> bag(std::max(bag_.size(), room));
    std::ranges::copy(recent_, recent.begin());
    std::ranges::copy(bag_, bag.begin());
    VoxelAudioSelector selector{};
    selector.state = state_;
    selector.cursor = cursor_;
    selector.recent = recent.data();
    selector.recent_length = recent_.size();
    selector.recent_capacity = recent.size();
    selector.bag = bag.data();
    selector.bag_length = bag_.size();
    selector.bag_capacity = bag.size();
    VoxelAudioSelection chosen{};
    voxel_audio_select(&selector, &shape, &chosen);

    state_ = selector.state;
    cursor_ = static_cast<std::size_t>(selector.cursor);
    recent_.assign(recent.begin(),
                   recent.begin() +
                       static_cast<std::ptrdiff_t>(selector.recent_length));
    bag_.assign(bag.begin(),
                bag.begin() + static_cast<std::ptrdiff_t>(selector.bag_length));
    AudioSelection selection;
    selection.entry = static_cast<std::size_t>(chosen.entry);
    selection.gain = chosen.gain;
    selection.pitch = chosen.pitch;
    return selection;
}

std::vector<std::string>
validate_audio_resource(const AudioResourceAsset& asset) {
    std::vector<std::string> problems;
    if (asset.entries.empty()) {
        problems.emplace_back("the selection resource has no entries");
    }
    float total = 0.0F;
    for (std::size_t index = 0; index < asset.entries.size(); ++index) {
        const AudioResourceEntry& entry = asset.entries[index];
        const std::string where = "entry " + std::to_string(index);
        if (!entry.clip.asset.valid()) {
            problems.push_back(where + " references no clip");
        }
        if (entry.weight < 0.0F) {
            problems.push_back(where + " has a negative weight");
        }
        if (entry.gain < 0.0F) {
            problems.push_back(where + " has a negative gain");
        }
        total += std::max(entry.weight, 0.0F);
    }
    if (!asset.entries.empty() && total <= 0.0F) {
        problems.emplace_back("every entry weight is zero");
    }
    if (asset.avoid_recent >= asset.entries.size() &&
        asset.entries.size() > 1) {
        problems.emplace_back(
            "avoid_recent must leave at least one entry available");
    }
    if (asset.gain.minimum < 0.0F || asset.gain.maximum < asset.gain.minimum) {
        problems.emplace_back("the gain range is inverted or negative");
    }
    if (asset.pitch.minimum <= 0.0F ||
        asset.pitch.maximum < asset.pitch.minimum) {
        problems.emplace_back("the pitch range is inverted or not positive");
    }
    return problems;
}

} // namespace voxel
