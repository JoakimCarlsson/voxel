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

struct ProjectEntry {
    std::string relative;
    std::filesystem::path absolute;
    EntryKind kind{EntryKind::Other};
};

enum class TreeChangeKind : std::uint8_t {
    Created,
    Modified,
    Removed,
    Rescanned,
};

struct TreeChange {
    TreeChangeKind kind{TreeChangeKind::Modified};
    std::string relative;
    EntryKind entry_kind{EntryKind::Other};
};

enum class DocumentAssetKind : std::uint8_t {
    Scene,
    Prefab,
    Ui,
    AudioResource,
    Animation,
    Particles,
};

[[nodiscard]] EntryKind entry_kind_of(const std::filesystem::path& path);
[[nodiscard]] bool is_document_entry(EntryKind kind) noexcept;
[[nodiscard]] bool is_placeable_entry(EntryKind kind) noexcept;
[[nodiscard]] bool is_editable_entry(EntryKind kind) noexcept;
[[nodiscard]] bool is_audio_entry(EntryKind kind) noexcept;
[[nodiscard]] bool is_ignored_directory(std::string_view name) noexcept;
[[nodiscard]] bool is_ignored_relative(std::string_view relative) noexcept;

[[nodiscard]] ProjectResult
create_project_folder(const std::filesystem::path& folder);
[[nodiscard]] ProjectResult
create_document_asset(const std::filesystem::path& path,
                      DocumentAssetKind kind);
[[nodiscard]] ProjectResult
remove_project_entry(const std::filesystem::path& path);

class ProjectTree final {
  public:
    ProjectTree();
    ~ProjectTree();

    ProjectTree(ProjectTree&&) noexcept;
    ProjectTree& operator=(ProjectTree&&) noexcept;
    ProjectTree(const ProjectTree&) = delete;
    ProjectTree& operator=(const ProjectTree&) = delete;

    void set_root(std::filesystem::path root);
    [[nodiscard]] const std::filesystem::path& root() const noexcept;

    void rescan();
    [[nodiscard]] std::vector<TreeChange> take_changes();

    [[nodiscard]] std::span<const ProjectEntry> files() const noexcept;
    [[nodiscard]] std::span<const ProjectEntry> folders() const noexcept;
    [[nodiscard]] bool watching() const noexcept;

  private:
    struct Impl;
    std::unique_ptr<Impl> impl_;
};

} // namespace voxel
