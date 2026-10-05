#include "assets/document_bridge.hpp"
#include "assets/file_io.hpp"
#include "assets/project_bridge.hpp"

#include <stdexcept>
#include <system_error>
#include <utility>
#include <voxel/asset_meta.hpp>
#include <voxel/audio_clip.hpp>

namespace voxel {
namespace {

/**
 * Extension appended to an asset path to name its metadata sidecar.
 */
constexpr const char* meta_extension = ".meta";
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
    ByteWriter request;
    request.string(path_text(asset));
    const std::vector<std::uint8_t> answer =
        project_call(ProjectOp::IsAsset, request);
    ByteReader reader{answer};
    return reader.boolean();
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

AssetIndex::AssetIndex() : handle_{voxel_project_index_create()} {}

AssetIndex::~AssetIndex() {
    if (handle_ != 0) {
        voxel_project_index_close(handle_);
    }
}

AssetIndex::AssetIndex(AssetIndex&& other) noexcept
    : handle_{std::exchange(other.handle_, 0)}, root_{std::move(other.root_)},
      entries_{std::move(other.entries_)},
      duplicates_{std::move(other.duplicates_)} {}

AssetIndex& AssetIndex::operator=(AssetIndex&& other) noexcept {
    if (this != &other) {
        if (handle_ != 0) {
            voxel_project_index_close(handle_);
        }
        handle_ = std::exchange(other.handle_, 0);
        root_ = std::move(other.root_);
        entries_ = std::move(other.entries_);
        duplicates_ = std::move(other.duplicates_);
    }
    return *this;
}

void AssetIndex::refresh() {
    entries_.clear();
    duplicates_.clear();
    const std::vector<std::uint8_t> answer =
        project_call(ProjectOp::IndexListing, handle_, ByteWriter{});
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

void AssetIndex::set_root(std::filesystem::path root) {
    ByteWriter request;
    request.string(path_text(root));
    static_cast<void>(project_call(ProjectOp::IndexSetRoot, handle_, request));
    root_ = std::move(root);
    refresh();
}

const std::filesystem::path& AssetIndex::root() const noexcept {
    return root_;
}

void AssetIndex::scan() {
    static_cast<void>(
        project_call(ProjectOp::IndexScan, handle_, ByteWriter{}));
    refresh();
}

void AssetIndex::add(Guid id, const std::string& relative) {
    ByteWriter request;
    request.guid(id);
    request.string(relative);
    static_cast<void>(project_call(ProjectOp::IndexAdd, handle_, request));
    refresh();
}

std::string AssetIndex::path_for(Guid id) const {
    ByteWriter request;
    request.guid(id);
    const std::vector<std::uint8_t> answer =
        project_call(ProjectOp::IndexPathFor, handle_, request);
    ByteReader reader{answer};
    return reader.string();
}

std::filesystem::path AssetIndex::absolute_for(Guid id) const {
    const std::string relative = path_for(id);
    if (relative.empty()) {
        return {};
    }
    return root_ / relative;
}

Guid AssetIndex::id_for(std::string_view relative) const noexcept {
    try {
        ByteWriter request;
        request.string(relative);
        const std::vector<std::uint8_t> answer =
            project_call(ProjectOp::IndexIdFor, handle_, request);
        ByteReader reader{answer};
        return reader.guid();
    } catch (const std::exception&) {
        return Guid{};
    }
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
