#include "assets/document_bridge.hpp"
#include "assets/file_io.hpp"

#include <algorithm>
#include <stdexcept>
#include <system_error>
#include <utility>
#include <voxel/animation_clip.hpp>
#include <voxel/asset_meta.hpp>
#include <voxel/audio_clip.hpp>
#include <voxel/audio_resource.hpp>
#include <voxel/particle_effect.hpp>

namespace voxel {
namespace {

/**
 * Extension appended to an asset path to name its metadata sidecar.
 */
constexpr const char* meta_extension = ".meta";
/**
 * @brief Lowercases ASCII letters.
 * @param value Text to convert.
 * @return The converted text.
 */
[[nodiscard]] std::string lowered(std::string value) {
    std::ranges::transform(value, value.begin(), [](char character) {
        return static_cast<char>(character >= 'A' && character <= 'Z'
                                     ? character - 'A' + 'a'
                                     : character);
    });
    return value;
}

/**
 * @brief Reads the asset identity and audio policy of an answer.
 * @param in Answer being read.
 * @return The sidecar contents.
 */
[[nodiscard]] AssetMeta get_meta(ByteReader& in) {
    AssetMeta meta;
    meta.id = in.guid();
    meta.audio_policy = static_cast<AudioStreamPolicy>(in.u8());
    return meta;
}

} // namespace

std::filesystem::path asset_meta_path(const std::filesystem::path& asset) {
    return std::filesystem::path{asset}.concat(meta_extension);
}

bool is_asset_path(const std::filesystem::path& asset) {
    const std::string extension = lowered(asset.extension().string());
    return extension == ".vox" || extension == ".scene" ||
           extension == ".prefab" || extension == ".ui" ||
           extension == audio_resource_extension ||
           extension == animation_clip_extension ||
           extension == particle_effect_extension || is_audio_extension(asset);
}

std::optional<AssetMeta> load_asset_meta(const std::filesystem::path& asset) {
    ByteWriter request;
    request.string(path_text(asset));
    const std::vector<std::uint8_t> answer =
        document_call(DocumentOp::MetaLoad, request);
    ByteReader reader{answer};
    if (!reader.boolean()) {
        return std::nullopt;
    }
    return get_meta(reader);
}

void save_asset_meta(const std::filesystem::path& asset,
                     const AssetMeta& meta) {
    ByteWriter request;
    request.string(path_text(asset));
    request.guid(meta.id);
    request.u8(static_cast<std::uint8_t>(meta.audio_policy));
    request.boolean(is_audio_extension(asset));
    static_cast<void>(document_call(DocumentOp::MetaSave, request));
}

AssetMeta ensure_asset_meta(const std::filesystem::path& asset) {
    ByteWriter request;
    request.string(path_text(asset));
    request.boolean(is_audio_extension(asset));
    const std::vector<std::uint8_t> answer =
        document_call(DocumentOp::MetaEnsure, request);
    ByteReader reader{answer};
    return get_meta(reader);
}

void AssetIndex::set_root(std::filesystem::path root) {
    root_ = std::move(root);
    entries_.clear();
    duplicates_.clear();
}

const std::filesystem::path& AssetIndex::root() const noexcept {
    return root_;
}

void AssetIndex::scan() {
    entries_.clear();
    duplicates_.clear();
    std::vector<std::string_view> extensions{
        ".vox",
        ".scene",
        ".prefab",
        ".ui",
        audio_resource_extension,
        animation_clip_extension,
        particle_effect_extension,
    };
    for (const std::string_view extension : audio_extensions()) {
        extensions.push_back(extension);
    }
    ByteWriter request;
    request.string(path_text(root_));
    request.count(extensions.size());
    for (const std::string_view extension : extensions) {
        request.string(extension);
    }
    const std::vector<std::uint8_t> answer =
        document_call(DocumentOp::Scan, request);
    ByteReader reader{answer};
    const std::size_t entries = reader.count();
    for (std::size_t index = 0; index < entries; ++index) {
        AssetIndexEntry entry;
        entry.id = reader.guid();
        entry.relative = reader.string();
        entries_.push_back(std::move(entry));
    }
    const std::size_t duplicates = reader.count();
    for (std::size_t index = 0; index < duplicates; ++index) {
        duplicates_.push_back(reader.string());
    }
}

void AssetIndex::add(Guid id, std::string relative) {
    if (!id.valid()) {
        return;
    }
    for (AssetIndexEntry& entry : entries_) {
        if (entry.id != id) {
            continue;
        }
        if (entry.relative != relative) {
            duplicates_.push_back(to_string(id) + " is used by " +
                                  entry.relative + " and " + relative);
        }
        return;
    }
    entries_.push_back(AssetIndexEntry{id, std::move(relative)});
}

std::string AssetIndex::path_for(Guid id) const {
    for (const AssetIndexEntry& entry : entries_) {
        if (entry.id == id) {
            return entry.relative;
        }
    }
    return {};
}

std::filesystem::path AssetIndex::absolute_for(Guid id) const {
    const std::string relative = path_for(id);
    if (relative.empty()) {
        return {};
    }
    return root_ / relative;
}

Guid AssetIndex::id_for(std::string_view relative) const noexcept {
    for (const AssetIndexEntry& entry : entries_) {
        if (entry.relative == relative) {
            return entry.id;
        }
    }
    return Guid{};
}

std::span<const AssetIndexEntry> AssetIndex::entries() const noexcept {
    return entries_;
}

std::span<const std::string> AssetIndex::duplicates() const noexcept {
    return duplicates_;
}

bool move_asset(const AssetMove& move, std::string& error) {
    ByteWriter request;
    request.string(path_text(move.from));
    request.string(path_text(move.to));
    request.string(path_text(move.journal_directory));
    try {
        static_cast<void>(document_call(DocumentOp::Move, request));
    } catch (const std::exception& problem) {
        error = problem.what();
        return false;
    }
    error.clear();
    return true;
}

Guid duplicate_asset(const std::filesystem::path& from,
                     const std::filesystem::path& to, std::string& error) {
    ByteWriter request;
    request.string(path_text(from));
    request.string(path_text(to));
    request.boolean(is_audio_extension(to));
    try {
        const std::vector<std::uint8_t> answer =
            document_call(DocumentOp::Duplicate, request);
        ByteReader reader{answer};
        error.clear();
        return reader.guid();
    } catch (const std::exception& problem) {
        error = problem.what();
        return Guid{};
    }
}

void recover_asset_moves(const std::filesystem::path& journal_directory) {
    if (journal_directory.empty()) {
        return;
    }
    ByteWriter request;
    request.string(path_text(journal_directory));
    static_cast<void>(document_call(DocumentOp::Recover, request));
}

} // namespace voxel
