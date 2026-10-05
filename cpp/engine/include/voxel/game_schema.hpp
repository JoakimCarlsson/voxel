#pragma once

#include <cstdint>
#include <filesystem>
#include <string>
#include <string_view>
#include <vector>
#include <voxel/component_type.hpp>

namespace voxel {

inline constexpr std::uint32_t schema_protocol_version = 1;

/** @brief The component types a built game executable exports for the editor.
 */
struct GameSchema {
    std::uint32_t protocol_version{schema_protocol_version};
    std::string build_id;
    std::string fingerprint;
    std::vector<ComponentTypeDescriptor> types;
};

/**
 * @brief Serializes a schema to JSON text.
 * @param schema Schema to write.
 * @return Document text.
 */
[[nodiscard]] std::string write_game_schema(const GameSchema& schema);
/**
 * @brief Parses a schema from JSON text.
 * @param source Document text.
 * @return The parsed schema.
 */
[[nodiscard]] GameSchema read_game_schema(std::string_view source);
/**
 * @brief Captures the game component types of a registry.
 * @param registry Registry to export.
 * @param build_id Identifier of the build.
 * @return The schema.
 */
[[nodiscard]] GameSchema export_game_schema(const ComponentRegistry& registry,
                                            std::string build_id);
/**
 * @brief Writes a schema to a file.
 * @param schema Schema to write.
 * @param path Destination path.
 */
void save_game_schema(const GameSchema& schema,
                      const std::filesystem::path& path);
/**
 * @brief Reads a schema from a file.
 * @param path Schema file path.
 * @return The parsed schema.
 */
[[nodiscard]] GameSchema load_game_schema(const std::filesystem::path& path);
/**
 * @brief Replaces a registry's game types with those of a schema.
 * @param schema Schema to apply.
 * @param registry Registry to update.
 */
void apply_game_schema(const GameSchema& schema, ComponentRegistry& registry);

/**
 * @brief Computes an identity for an executable.
 * @param executable Executable path.
 * @return Hash of the file size and write time, empty when unreadable.
 */
[[nodiscard]] std::string
executable_identity(const std::filesystem::path& executable);

} // namespace voxel
