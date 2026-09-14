#pragma once

#include <cstdint>
#include <filesystem>
#include <string>
#include <vector>

namespace voxel::editor {

enum class AssetKind : std::uint8_t { Vox, Scene, Prefab };

struct AssetEntry {
    std::string relative;
    std::filesystem::path absolute;
    std::filesystem::file_time_type modified{};
    AssetKind kind{AssetKind::Vox};
};

class AssetWatch final {
  public:
    void set_root(std::filesystem::path root);
    [[nodiscard]] const std::filesystem::path& root() const noexcept;

    void scan();
    [[nodiscard]] std::vector<std::string> poll_changes();

    [[nodiscard]] const std::vector<AssetEntry>& entries() const noexcept;

  private:
    [[nodiscard]] std::vector<AssetEntry> collect() const;

    std::filesystem::path root_;
    std::vector<AssetEntry> entries_;
};

} // namespace voxel::editor
