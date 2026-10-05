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

/**
 * @brief Serializes a scene to JSON text.
 * @param asset Scene to write.
 * @return Document text.
 */
[[nodiscard]] std::string write_scene_text(const SceneAsset& asset);
/**
 * @brief Parses a scene from JSON text.
 * @param source Document text.
 * @return The parsed scene.
 */
[[nodiscard]] SceneAsset read_scene_text(std::string_view source);
/**
 * @brief Serializes a prefab to JSON text.
 * @param asset Prefab to write.
 * @return Document text.
 */
[[nodiscard]] std::string write_prefab_text(const PrefabAsset& asset);
/**
 * @brief Parses a prefab from JSON text.
 * @param source Document text.
 * @return The parsed prefab.
 */
[[nodiscard]] PrefabAsset read_prefab_text(std::string_view source);
/**
 * @brief Serializes a user interface document to JSON text.
 * @param asset Document to write.
 * @return Document text.
 */
[[nodiscard]] std::string write_ui_text(const UiAsset& asset);
/**
 * @brief Parses a user interface document from JSON text.
 * @param source Document text.
 * @return The parsed document.
 */
[[nodiscard]] UiAsset read_ui_text(std::string_view source);

/**
 * @brief Loads a scene file.
 * @param path Path of the .scene file.
 * @return The parsed scene.
 */
[[nodiscard]] SceneAsset load_scene(const std::filesystem::path& path);
/**
 * @brief Loads a prefab file.
 * @param path Path of the .prefab file.
 * @return The parsed prefab.
 */
[[nodiscard]] PrefabAsset load_prefab(const std::filesystem::path& path);
/**
 * @brief Loads a user interface file.
 * @param path Path of the .ui file.
 * @return The parsed document.
 */
[[nodiscard]] UiAsset load_ui(const std::filesystem::path& path);

/**
 * @brief Saves a scene file.
 * @param asset Scene to write.
 * @param path Destination path.
 * @param backup_directory Directory for backups of the replaced file.
 * @return Identifier stored with the scene.
 */
Guid save_scene(const SceneAsset& asset, const std::filesystem::path& path,
                const std::filesystem::path& backup_directory = {});
/**
 * @brief Saves a prefab file.
 * @param asset Prefab to write.
 * @param path Destination path.
 * @param backup_directory Directory for backups of the replaced file.
 * @return Identifier stored with the prefab.
 */
Guid save_prefab(const PrefabAsset& asset, const std::filesystem::path& path,
                 const std::filesystem::path& backup_directory = {});
/**
 * @brief Saves a user interface file.
 * @param asset Document to write.
 * @param path Destination path.
 * @param backup_directory Directory for backups of the replaced file.
 * @return Identifier stored with the document.
 */
Guid save_ui(const UiAsset& asset, const std::filesystem::path& path,
             const std::filesystem::path& backup_directory = {});

} // namespace voxel
