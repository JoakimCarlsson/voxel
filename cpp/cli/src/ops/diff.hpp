#pragma once

#include "command/context.hpp"
#include "document/document.hpp"
#include "output/value.hpp"

#include <filesystem>
#include <optional>
#include <string>
#include <voxel/entity_document.hpp>
#include <voxel/scene_asset.hpp>

namespace voxel::cli {

/**
 * @brief Lists the differences between two versions of a document's entities
 * and prefab instances.
 * @param registry The component types used to label properties.
 * @param relative The document path used in addresses.
 * @param before The earlier version.
 * @param after The later version.
 * @return An array of change rows with change, address, detail, before and
 * after.
 */
[[nodiscard]] Value document_diff(const ComponentRegistry& registry,
                                  const std::string& relative,
                                  const EntityDocument& before,
                                  const EntityDocument& after);

/**
 * @brief Reports whether two scene settings differ.
 * @param relative The document path.
 * @param before The earlier settings.
 * @param after The later settings.
 * @return An array holding one settings row, or empty when they are equal.
 */
[[nodiscard]] Value settings_diff(const std::string& relative,
                                  const SceneSettings& before,
                                  const SceneSettings& after);

/**
 * @brief Reads a document as stored in a git revision.
 * @param root The project root.
 * @param spec The git object, such as HEAD:path or :2:path.
 * @param kind The kind of document.
 * @param settings The scene settings; replaced by the revision's on success.
 * @param error Receives the reason on failure.
 * @return The entities, or an empty optional on failure.
 */
[[nodiscard]] std::optional<EntityDocument>
read_revision(const std::filesystem::path& root, const std::string& spec,
              authoring::DocumentKind kind, SceneSettings& settings,
              std::string& error);

} // namespace voxel::cli
