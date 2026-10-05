#pragma once

#include <cstdint>
#include <filesystem>
#include <optional>
#include <span>
#include <string>
#include <string_view>
#include <vector>
#include <voxel/audio.hpp>
#include <voxel/guid.hpp>

namespace voxel {

/** @brief The persisted metadata stored beside an asset. */
struct AssetMeta {
    Guid id{};
    AudioStreamPolicy audio_policy{AudioStreamPolicy::Automatic};
};

/** @brief An asset identifier and its path relative to the root. */
struct AssetIndexEntry {
    Guid id{};
    std::string relative;
};

/**
 * @brief Returns the sidecar path of an asset.
 * @param asset Asset path.
 * @return Path of the .meta file.
 */
[[nodiscard]] std::filesystem::path
asset_meta_path(const std::filesystem::path& asset);
/**
 * @brief Tells whether a path has an asset extension.
 * @param asset Path to test.
 * @return True for a recognised asset type.
 */
[[nodiscard]] bool is_asset_path(const std::filesystem::path& asset);
/**
 * @brief Reads an asset's sidecar if it exists.
 * @param asset Asset path.
 * @return The metadata, or nothing when no sidecar exists.
 */
[[nodiscard]] std::optional<AssetMeta>
load_asset_meta(const std::filesystem::path& asset);
/**
 * @brief Writes an asset's sidecar.
 * @param asset Asset path.
 * @param meta Metadata to store.
 */
void save_asset_meta(const std::filesystem::path& asset, const AssetMeta& meta);
/**
 * @brief Loads an asset's sidecar, creating it with a new identifier when
 * missing.
 * @param asset Asset path.
 * @return The metadata.
 */
[[nodiscard]] AssetMeta ensure_asset_meta(const std::filesystem::path& asset);

/** @brief Maps asset identifiers to paths under a root. */
class AssetIndex final {
  public:
    /** @brief Creates an empty index with no root. */
    AssetIndex();
    /** @brief Releases the index. */
    ~AssetIndex();

    /** @brief Takes over another index's entries. */
    AssetIndex(AssetIndex&& other) noexcept;
    /** @brief Takes over another index's entries. */
    AssetIndex& operator=(AssetIndex&& other) noexcept;
    /** @brief Copying is disabled. */
    AssetIndex(const AssetIndex&) = delete;
    /** @brief Copy assignment is disabled. */
    AssetIndex& operator=(const AssetIndex&) = delete;

    /**
     * @brief Sets the root directory.
     * @param root Root directory.
     */
    void set_root(std::filesystem::path root);
    /**
     * @brief Returns the root directory.
     * @return Root directory.
     */
    [[nodiscard]] const std::filesystem::path& root() const noexcept;

    /** @brief Walks the root and rebuilds the entries, recording duplicate
     * identifiers. */
    void scan();
    /**
     * @brief Adds an entry.
     * @param id Asset identifier.
     * @param relative Path relative to the root.
     */
    void add(Guid id, const std::string& relative);

    /**
     * @brief Finds the path of an identifier.
     * @param id Asset identifier.
     * @return Relative path, empty when unknown.
     */
    [[nodiscard]] std::string path_for(Guid id) const;
    /**
     * @brief Finds the absolute path of an identifier.
     * @param id Asset identifier.
     * @return Absolute path, empty when unknown.
     */
    [[nodiscard]] std::filesystem::path absolute_for(Guid id) const;
    /**
     * @brief Finds the identifier of a path.
     * @param relative Path relative to the root.
     * @return Identifier, invalid when unknown.
     */
    [[nodiscard]] Guid id_for(std::string_view relative) const noexcept;
    /**
     * @brief Returns every entry.
     * @return View of the entries.
     */
    [[nodiscard]] std::span<const AssetIndexEntry> entries() const noexcept;
    /**
     * @brief Returns the paths found carrying an already used identifier.
     * @return View of duplicate paths.
     */
    [[nodiscard]] std::span<const std::string> duplicates() const noexcept;

  private:
    /** @brief Copies the entries and duplicates of the index into the read
     * copy. */
    void refresh();

    std::uint64_t handle_{};
    std::filesystem::path root_;
    std::vector<AssetIndexEntry> entries_;
    std::vector<std::string> duplicates_;
};

/** @brief A request to move an asset and its sidecar. */
struct AssetMove {
    std::filesystem::path from;
    std::filesystem::path to;
    std::filesystem::path journal_directory;
};

/**
 * @brief Moves an asset with its sidecar, journalling for crash recovery.
 * @param move Source, destination and journal directory.
 * @param error Receives the failure reason.
 * @return True on success.
 */
[[nodiscard]] bool move_asset(const AssetMove& move, std::string& error);
/**
 * @brief Copies an asset and gives the copy a new identifier.
 * @param from Source path.
 * @param to Destination path.
 * @param error Receives the failure reason.
 * @return Identifier of the copy.
 */
[[nodiscard]] Guid duplicate_asset(const std::filesystem::path& from,
                                   const std::filesystem::path& to,
                                   std::string& error);
/**
 * @brief Completes or rolls back moves left in a journal directory.
 * @param journal_directory Directory holding journal records.
 */
void recover_asset_moves(const std::filesystem::path& journal_directory);

} // namespace voxel
