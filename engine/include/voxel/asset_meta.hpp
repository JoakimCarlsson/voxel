#pragma once

#include <filesystem>
#include <optional>
#include <span>
#include <string>
#include <string_view>
#include <vector>
#include <voxel/audio.hpp>
#include <voxel/guid.hpp>

namespace voxel {

struct AssetMeta {
    Guid id{};
    AudioStreamPolicy audio_policy{AudioStreamPolicy::Automatic};
};

struct AssetIndexEntry {
    Guid id{};
    std::string relative;
};

[[nodiscard]] std::filesystem::path
asset_meta_path(const std::filesystem::path& asset);
[[nodiscard]] bool is_asset_path(const std::filesystem::path& asset);
[[nodiscard]] std::optional<AssetMeta>
load_asset_meta(const std::filesystem::path& asset);
void save_asset_meta(const std::filesystem::path& asset, const AssetMeta& meta);
[[nodiscard]] AssetMeta ensure_asset_meta(const std::filesystem::path& asset);

class AssetIndex final {
  public:
    void set_root(std::filesystem::path root);
    [[nodiscard]] const std::filesystem::path& root() const noexcept;

    void scan();
    void add(Guid id, std::string relative);

    [[nodiscard]] std::string path_for(Guid id) const;
    [[nodiscard]] std::filesystem::path absolute_for(Guid id) const;
    [[nodiscard]] Guid id_for(std::string_view relative) const noexcept;
    [[nodiscard]] std::span<const AssetIndexEntry> entries() const noexcept;
    [[nodiscard]] std::span<const std::string> duplicates() const noexcept;

  private:
    std::filesystem::path root_;
    std::vector<AssetIndexEntry> entries_;
    std::vector<std::string> duplicates_;
};

struct AssetMove {
    std::filesystem::path from;
    std::filesystem::path to;
    std::filesystem::path journal_directory;
};

[[nodiscard]] bool move_asset(const AssetMove& move, std::string& error);
[[nodiscard]] Guid duplicate_asset(const std::filesystem::path& from,
                                   const std::filesystem::path& to,
                                   std::string& error);
void recover_asset_moves(const std::filesystem::path& journal_directory);

} // namespace voxel
