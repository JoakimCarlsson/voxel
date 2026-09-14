#pragma once

#include <filesystem>
#include <memory>
#include <string_view>
#include <voxel/asset_meta.hpp>
#include <voxel/property.hpp>
#include <voxel/scene_asset.hpp>
#include <voxel/vox_model.hpp>

namespace voxel {

class AssetLibrary final {
  public:
    explicit AssetLibrary(std::filesystem::path root);
    ~AssetLibrary();

    AssetLibrary(AssetLibrary&&) noexcept;
    AssetLibrary& operator=(AssetLibrary&&) noexcept;
    AssetLibrary(const AssetLibrary&) = delete;
    AssetLibrary& operator=(const AssetLibrary&) = delete;

    [[nodiscard]] const std::filesystem::path& root() const noexcept;
    [[nodiscard]] AssetIndex& index() noexcept;
    [[nodiscard]] const AssetIndex& index() const noexcept;
    void rescan();

    [[nodiscard]] std::string resolve(const AssetReference& reference) const;

    [[nodiscard]] const VoxModel& vox_model(std::string_view path);
    [[nodiscard]] const VoxModel& vox_model(const AssetReference& reference);
    [[nodiscard]] const PrefabAsset& prefab(std::string_view path);
    [[nodiscard]] const PrefabAsset& prefab(const AssetReference& reference);

    void add_vox_model(std::string_view path, VoxModel model);
    void add_prefab(std::string_view path, PrefabAsset value);

    void forget(std::string_view path);
    void clear() noexcept;

  private:
    struct Impl;
    std::unique_ptr<Impl> impl_;
};

} // namespace voxel
