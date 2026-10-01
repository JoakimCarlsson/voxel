#pragma once

#include <cstdint>
#include <filesystem>
#include <memory>
#include <span>
#include <string>
#include <string_view>
#include <vector>
#include <voxel/project.hpp>

namespace voxel {

/** @brief Classification of a project file or folder by extension. */
enum class EntryKind : std::uint8_t {
    Folder,
    Vox,
    Scene,
    Prefab,
    Ui,
    Audio,
    AudioResource,
    Animation,
    Particles,
    Source,
    Text,
    Other,
};

/** @brief A file or folder in a project, by relative and absolute path. */
struct ProjectEntry {
    std::string relative;
    std::filesystem::path absolute;
    EntryKind kind{EntryKind::Other};
};

/** @brief How a project entry changed on disk. */
enum class TreeChangeKind : std::uint8_t {
    Created,
    Modified,
    Removed,
    Rescanned,
};

/** @brief A coalesced change to one project entry. */
struct TreeChange {
    TreeChangeKind kind{TreeChangeKind::Modified};
    std::string relative;
    EntryKind entry_kind{EntryKind::Other};
};

/** @brief A kind of authored document that can be created empty. */
enum class DocumentAssetKind : std::uint8_t {
    Scene,
    Prefab,
    Ui,
    AudioResource,
    Animation,
    Particles,
};

/** @return The entry kind implied by the path's extension, case-insensitive. */
[[nodiscard]] EntryKind entry_kind_of(const std::filesystem::path& path);
/** @return True for scenes, prefabs and UI documents. */
[[nodiscard]] bool is_document_entry(EntryKind kind) noexcept;
/** @return True for kinds that can be added to a scene as an entity. */
[[nodiscard]] bool is_placeable_entry(EntryKind kind) noexcept;
/** @return True for source and plain text files. */
[[nodiscard]] bool is_editable_entry(EntryKind kind) noexcept;
/** @return True for audio files and audio resource documents. */
[[nodiscard]] bool is_audio_entry(EntryKind kind) noexcept;
/** @return True for hidden directories and names the project tree skips. */
[[nodiscard]] bool is_ignored_directory(std::string_view name) noexcept;
/** @return True when any component of the relative path is an ignored
 * directory. */
[[nodiscard]] bool is_ignored_relative(std::string_view relative) noexcept;

/** @brief Creates a folder, failing when the path already exists. */
[[nodiscard]] ProjectResult
create_project_folder(const std::filesystem::path& folder);
/** @brief Writes an empty document of the given kind, failing when the path
 * exists. */
[[nodiscard]] ProjectResult
create_document_asset(const std::filesystem::path& path,
                      DocumentAssetKind kind);
/** @brief Deletes a file with its asset sidecar, or a folder recursively. */
[[nodiscard]] ProjectResult
remove_project_entry(const std::filesystem::path& path);

/** @brief A scanned listing of a project directory kept current by a directory
 * watch. */
class ProjectTree final {
  public:
    /** @brief Creates an empty tree with no root. */
    ProjectTree();
    /** @brief Stops watching and releases the listing. */
    ~ProjectTree();

    /** @brief Takes over another tree's listing and watch. */
    ProjectTree(ProjectTree&&) noexcept;
    /** @brief Takes over another tree's listing and watch. */
    ProjectTree& operator=(ProjectTree&&) noexcept;
    /** @brief Copying is disabled. */
    ProjectTree(const ProjectTree&) = delete;
    /** @brief Copy assignment is disabled. */
    ProjectTree& operator=(const ProjectTree&) = delete;

    /** @brief Scans a new root and starts watching it; does nothing when the
     * root is unchanged. */
    void set_root(std::filesystem::path root);
    /** @return The scanned root directory. */
    [[nodiscard]] const std::filesystem::path& root() const noexcept;

    /** @brief Rebuilds the listing from disk. */
    void rescan();
    /** @return The changes ready since the last call, already applied to the
     * listing. */
    [[nodiscard]] std::vector<TreeChange> take_changes();

    /** @return Every file under the root, sorted. */
    [[nodiscard]] std::span<const ProjectEntry> files() const noexcept;
    /** @return Every folder under the root, sorted. */
    [[nodiscard]] std::span<const ProjectEntry> folders() const noexcept;
    /** @return True while the directory watch is active. */
    [[nodiscard]] bool watching() const noexcept;

  private:
    struct Impl;
    std::unique_ptr<Impl> impl_;
};

} // namespace voxel
