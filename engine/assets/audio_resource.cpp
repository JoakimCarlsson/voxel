#include "assets/document_bridge.hpp"
#include "audio/audio_bridge.hpp"

#include <algorithm>
#include <voxel/audio_resource.hpp>

namespace voxel {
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
    ByteWriter request;
    request.u8(static_cast<std::uint8_t>(DocumentFormat::AudioResource));
    put_audio_resource(request, asset);
    return answer_text(document_call(DocumentOp::WriteText, request));
}

AudioResourceAsset read_audio_resource_text(std::string_view source) {
    ByteWriter request;
    request.u8(static_cast<std::uint8_t>(DocumentFormat::AudioResource));
    request.string(source);
    const std::vector<std::uint8_t> answer =
        document_call(DocumentOp::ReadText, request);
    ByteReader reader{answer};
    return get_audio_resource(reader);
}

AudioResourceAsset load_audio_resource(const std::filesystem::path& path) {
    ByteWriter request;
    request.u8(static_cast<std::uint8_t>(DocumentFormat::AudioResource));
    request.string(path_text(path));
    const std::vector<std::uint8_t> answer =
        document_call(DocumentOp::Load, request);
    ByteReader reader{answer};
    return get_audio_resource(reader);
}

Guid save_audio_resource(const AudioResourceAsset& asset,
                         const std::filesystem::path& path,
                         const std::filesystem::path& backup_directory) {
    ByteWriter request;
    request.u8(static_cast<std::uint8_t>(DocumentFormat::AudioResource));
    put_audio_resource(request, asset);
    request.string(path_text(path));
    request.string(path_text(backup_directory));
    const std::vector<std::uint8_t> answer =
        document_call(DocumentOp::Save, request);
    ByteReader reader{answer};
    return reader.guid();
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
    ByteWriter request;
    request.u8(static_cast<std::uint8_t>(DocumentFormat::AudioResource));
    put_audio_resource(request, asset);
    const std::vector<std::uint8_t> answer =
        document_call(DocumentOp::ValidateAsset, request);
    ByteReader reader{answer};
    return get_strings(reader);
}

} // namespace voxel
