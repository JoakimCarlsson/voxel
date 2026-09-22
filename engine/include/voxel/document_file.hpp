#pragma once

#include <cstdint>
#include <filesystem>
#include <string>
#include <string_view>
#include <voxel/scene_asset.hpp>

namespace voxel {

inline constexpr std::uint32_t scene_format_version = 1;
inline constexpr std::uint32_t prefab_format_version = 1;
inline constexpr std::uint32_t ui_format_version = 1;

[[nodiscard]] std::string write_scene_text(const SceneAsset& asset);
[[nodiscard]] SceneAsset read_scene_text(std::string_view source);
[[nodiscard]] std::string write_prefab_text(const PrefabAsset& asset);
[[nodiscard]] PrefabAsset read_prefab_text(std::string_view source);
[[nodiscard]] std::string write_ui_text(const UiAsset& asset);
[[nodiscard]] UiAsset read_ui_text(std::string_view source);

[[nodiscard]] SceneAsset load_scene(const std::filesystem::path& path);
[[nodiscard]] PrefabAsset load_prefab(const std::filesystem::path& path);
[[nodiscard]] UiAsset load_ui(const std::filesystem::path& path);

Guid save_scene(const SceneAsset& asset, const std::filesystem::path& path,
                const std::filesystem::path& backup_directory = {});
Guid save_prefab(const PrefabAsset& asset, const std::filesystem::path& path,
                 const std::filesystem::path& backup_directory = {});
Guid save_ui(const UiAsset& asset, const std::filesystem::path& path,
             const std::filesystem::path& backup_directory = {});

} // namespace voxel
