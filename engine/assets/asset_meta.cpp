#include "assets/file_io.hpp"
#include "assets/json.hpp"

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
 * Version written to every metadata sidecar.
 */
constexpr double meta_format_version = 1;
/**
 * Extension appended to an asset path to name its metadata sidecar.
 */
constexpr const char* meta_extension = ".meta";
/**
 * Extension of the move journal records.
 */
constexpr const char* journal_extension = ".move";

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
 * @brief Computes a path relative to a root with forward slashes.
 * @param root Base directory.
 * @param path Path under the root.
 * @return The relative path, empty when it cannot be computed.
 */
[[nodiscard]] std::string relative_of(const std::filesystem::path& root,
                                      const std::filesystem::path& path) {
    std::error_code failed;
    return std::filesystem::relative(path, root, failed).generic_string();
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
    const std::filesystem::path path = asset_meta_path(asset);
    std::error_code failed;
    if (!std::filesystem::exists(path, failed)) {
        return std::nullopt;
    }
    const json::Value document = json::parse(read_text_file(path));
    const std::optional<Guid> id =
        guid_from_string(document.string_or("id", {}));
    if (!id.has_value()) {
        throw std::runtime_error{"asset metadata " + path.string() +
                                 " has no usable identifier"};
    }
    return AssetMeta{*id, audio_stream_policy_from_key(
                              document.string_or("audio_policy", "automatic"))};
}

void save_asset_meta(const std::filesystem::path& asset,
                     const AssetMeta& meta) {
    json::Value document = json::Value::object();
    document.set("format_version", json::Value::number(meta_format_version));
    document.set("id", json::Value::text(to_string(meta.id)));
    if (is_audio_extension(asset)) {
        document.set("audio_policy",
                     json::Value::text(std::string{
                         audio_stream_policy_key(meta.audio_policy)}));
    }
    replace_text_file(asset_meta_path(asset), json::write(document), {});
}

AssetMeta ensure_asset_meta(const std::filesystem::path& asset) {
    if (const std::optional<AssetMeta> existing = load_asset_meta(asset)) {
        return *existing;
    }
    const AssetMeta meta{generate_guid(), AudioStreamPolicy::Automatic};
    save_asset_meta(asset, meta);
    return meta;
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
    std::error_code failed;
    if (root_.empty() || !std::filesystem::is_directory(root_, failed)) {
        return;
    }
    for (std::filesystem::recursive_directory_iterator
             iterator{root_,
                      std::filesystem::directory_options::
                          skip_permission_denied,
                      failed},
         end;
         iterator != end; iterator.increment(failed)) {
        if (failed) {
            break;
        }
        const std::filesystem::path& path = iterator->path();
        if (path.filename().string().front() == '.') {
            if (iterator->is_directory(failed)) {
                iterator.disable_recursion_pending();
            }
            continue;
        }
        if (!iterator->is_regular_file(failed) || !is_asset_path(path)) {
            continue;
        }
        std::optional<AssetMeta> meta;
        try {
            meta = load_asset_meta(path);
        } catch (const std::exception&) {
            meta = std::nullopt;
        }
        if (!meta.has_value()) {
            continue;
        }
        add(meta->id, relative_of(root_, path));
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
    std::error_code failed;
    if (!std::filesystem::exists(move.from, failed)) {
        error = "no such asset " + move.from.string();
        return false;
    }
    if (std::filesystem::exists(move.to, failed)) {
        error = move.to.string() + " already exists";
        return false;
    }
    std::filesystem::path journal;
    if (!move.journal_directory.empty()) {
        std::filesystem::create_directories(move.journal_directory, failed);
        journal = move.journal_directory /
                  (move.from.filename().string() + journal_extension);
        json::Value record = json::Value::object();
        record.set("from", json::Value::text(move.from.generic_string()));
        record.set("to", json::Value::text(move.to.generic_string()));
        try {
            write_text_file(journal, json::write(record));
        } catch (const std::exception& problem) {
            error = problem.what();
            return false;
        }
    }

    std::filesystem::rename(move.from, move.to, failed);
    if (failed) {
        error =
            "could not move " + move.from.string() + ": " + failed.message();
        std::error_code removed;
        std::filesystem::remove(journal, removed);
        return false;
    }
    const std::filesystem::path meta_from = asset_meta_path(move.from);
    if (std::filesystem::exists(meta_from, failed)) {
        std::filesystem::rename(meta_from, asset_meta_path(move.to), failed);
        if (failed) {
            error = "moved " + move.from.string() +
                    " but could not move its metadata: " + failed.message();
            return false;
        }
    }
    std::error_code removed;
    std::filesystem::remove(journal, removed);
    error.clear();
    return true;
}

Guid duplicate_asset(const std::filesystem::path& from,
                     const std::filesystem::path& to, std::string& error) {
    std::error_code failed;
    std::filesystem::copy_file(from, to, failed);
    if (failed) {
        error = "could not copy " + from.string() + ": " + failed.message();
        return Guid{};
    }
    const AssetMeta meta{generate_guid(), AudioStreamPolicy::Automatic};
    try {
        save_asset_meta(to, meta);
    } catch (const std::exception& problem) {
        error = problem.what();
        return Guid{};
    }
    error.clear();
    return meta.id;
}

void recover_asset_moves(const std::filesystem::path& journal_directory) {
    std::error_code failed;
    if (journal_directory.empty() ||
        !std::filesystem::is_directory(journal_directory, failed)) {
        return;
    }
    for (const std::filesystem::directory_entry& entry :
         std::filesystem::directory_iterator{journal_directory, failed}) {
        if (entry.path().extension() != journal_extension) {
            continue;
        }
        try {
            const json::Value record =
                json::parse(read_text_file(entry.path()));
            const std::filesystem::path from{record.string_or("from", {})};
            const std::filesystem::path to{record.string_or("to", {})};
            if (std::filesystem::exists(to, failed)) {
                const std::filesystem::path meta_from = asset_meta_path(from);
                if (std::filesystem::exists(meta_from, failed)) {
                    std::filesystem::rename(meta_from, asset_meta_path(to),
                                            failed);
                }
            }
        } catch (const std::exception&) {
            std::error_code discarded;
            std::filesystem::remove(entry.path(), discarded);
            continue;
        }
        std::error_code removed;
        std::filesystem::remove(entry.path(), removed);
    }
}

} // namespace voxel
