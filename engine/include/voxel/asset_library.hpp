#pragma once

#include <filesystem>
#include <memory>
#include <string_view>
#include <voxel/prefab.hpp>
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

    [[nodiscard]] const VoxModel& vox_model(std::string_view path);
    [[nodiscard]] const Prefab& prefab(std::string_view path);

    void add_vox_model(std::string_view path, VoxModel model);
    void add_prefab(std::string_view path, Prefab value);

    void clear() noexcept;

  private:
    struct Impl;
    std::unique_ptr<Impl> impl_;
};

} // namespace voxel
