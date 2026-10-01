#include "assets/file_io.hpp"
#include "assets/json.hpp"
#include "assets/property_json.hpp"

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

std::uint64_t AudioSelector::next() noexcept {
    state_ += 0x9E3779B97F4A7C15ull;
    std::uint64_t value = state_;
    value = (value ^ (value >> 30u)) * 0xBF58476D1CE4E5B9ull;
    value = (value ^ (value >> 27u)) * 0x94D049BB133111EBull;
    return value ^ (value >> 31u);
}

float AudioSelector::unit() noexcept {
    return static_cast<float>(next() >> 40u) / 16777216.0F;
}

void AudioSelector::reset() noexcept {
    cursor_ = 0;
    recent_.clear();
    bag_.clear();
}

AudioSelection AudioSelector::select(const AudioResourceAsset& asset) {
    AudioSelection selection;
    const std::size_t count = asset.entries.size();
    if (count == 0) {
        selection.gain = -1.0F;
        return selection;
    }
    const std::size_t avoid =
        std::min<std::size_t>(asset.avoid_recent, count > 1 ? count - 1 : 0);

    std::size_t chosen = 0;
    switch (asset.mode) {
    case AudioSelectionMode::Sequential:
        chosen = cursor_ % count;
        cursor_ = (cursor_ + 1) % count;
        break;
    case AudioSelectionMode::Shuffle: {
        if (bag_.empty()) {
            bag_.resize(count);
            for (std::size_t index = 0; index < count; ++index) {
                bag_[index] = index;
            }
            for (std::size_t index = count; index > 1; --index) {
                const std::size_t swap =
                    static_cast<std::size_t>(next() % index);
                std::swap(bag_[index - 1], bag_[swap]);
            }
            if (!recent_.empty() && count > 1 &&
                bag_.back() == recent_.back()) {
                std::swap(bag_.back(), bag_.front());
            }
        }
        chosen = bag_.back();
        bag_.pop_back();
        break;
    }
    case AudioSelectionMode::Random: {
        float total = 0.0F;
        for (std::size_t index = 0; index < count; ++index) {
            if (std::ranges::find(recent_, index) == recent_.end()) {
                total += std::max(asset.entries[index].weight, 0.0F);
            }
        }
        if (total <= 0.0F) {
            recent_.clear();
            for (const AudioResourceEntry& entry : asset.entries) {
                total += std::max(entry.weight, 0.0F);
            }
        }
        if (total <= 0.0F) {
            chosen = static_cast<std::size_t>(next() % count);
            break;
        }
        float ticket = unit() * total;
        chosen = count - 1;
        for (std::size_t index = 0; index < count; ++index) {
            if (std::ranges::find(recent_, index) != recent_.end()) {
                continue;
            }
            ticket -= std::max(asset.entries[index].weight, 0.0F);
            if (ticket <= 0.0F) {
                chosen = index;
                break;
            }
        }
        break;
    }
    }

    if (avoid > 0) {
        std::erase(recent_, chosen);
        recent_.push_back(chosen);
        while (recent_.size() > avoid) {
            recent_.erase(recent_.begin());
        }
    }

    const AudioResourceEntry& entry = asset.entries[chosen];
    selection.entry = chosen;
    selection.gain =
        std::max(entry.gain, 0.0F) *
        (asset.gain.fixed()
             ? asset.gain.minimum
             : asset.gain.minimum +
                   (unit() * (asset.gain.maximum - asset.gain.minimum)));
    selection.pitch =
        asset.pitch.fixed()
            ? asset.pitch.minimum
            : asset.pitch.minimum +
                  (unit() * (asset.pitch.maximum - asset.pitch.minimum));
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
