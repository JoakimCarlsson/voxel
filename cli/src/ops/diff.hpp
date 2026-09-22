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

[[nodiscard]] Value document_diff(const ComponentRegistry& registry,
                                  const std::string& relative,
                                  const EntityDocument& before,
                                  const EntityDocument& after);

[[nodiscard]] Value settings_diff(const std::string& relative,
                                  const SceneSettings& before,
                                  const SceneSettings& after);

[[nodiscard]] std::optional<EntityDocument>
read_revision(const std::filesystem::path& root, const std::string& spec,
              authoring::DocumentKind kind, SceneSettings& settings,
              std::string& error);

} // namespace voxel::cli
